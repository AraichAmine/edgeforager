//! Versioned, private snapshots. Publication never replaces a profile, even
//! when the target was created after validation or is an empty directory.
mod data;
mod database;

use crate::{digest, home};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ffi::CString,
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

#[derive(clap::Subcommand)]
pub enum Commands {
    /// Save a private snapshot of settings and research. Stop active scans first
    Backup {
        /// New snapshot directory. Defaults to a timestamped directory under backups/
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Verify a trusted snapshot and recover into a new, stopped profile
    Restore {
        archive: PathBuf,
        /// New profile directory. Defaults to a sibling of the active profile
        #[arg(long)]
        to: Option<PathBuf>,
    },
    /// Recover a prior profile alongside the current one. Does not downgrade the binary
    Rollback {
        /// Defaults to the latest local backup for this profile
        archive: Option<PathBuf>,
        #[arg(long)]
        to: Option<PathBuf>,
    },
}

impl Commands {
    pub fn run(self) -> Result<()> {
        match self {
            Self::Backup { output } => backup(output),
            Self::Restore { archive, to } => restore(archive, to),
            Self::Rollback { archive, to } => restore(
                match archive {
                    Some(path) => path,
                    None => latest()?,
                },
                to,
            ),
        }
    }
}

fn stamp() -> String {
    format!(
        "{}-{}",
        chrono::Utc::now().format("%Y%m%dT%H%M%S%9fZ"),
        uuid::Uuid::new_v4().simple()
    )
}

fn directory(path: &Path) -> Result<PathBuf> {
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "Expected a directory, without symlinks"
    );
    Ok(path.canonicalize()?)
}

fn regular(path: &Path) -> Result<File> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.nlink() == 1,
        "Expected a regular file without hard links"
    );
    Ok(file)
}

fn private_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn sum(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut regular(path)?, &mut hash)?;
    Ok(hex::encode(hash.finalize()))
}

fn destination(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let parent = directory(path.parent().context("Specify a new directory")?)
        .context("Choose an existing parent directory")?;
    let target = parent.join(path.file_name().context("Specify a directory name")?);
    ensure!(
        target
            .to_str()
            .is_some_and(|s| !s.chars().any(char::is_control)),
        "Choose a UTF-8 path without control characters"
    );
    ensure!(
        matches!(target.symlink_metadata(), Err(e) if e.kind()==io::ErrorKind::NotFound),
        "Destination already exists or is inaccessible. Choose a new directory."
    );
    Ok(target)
}

fn publish(temp: tempfile::TempDir, target: &Path) -> Result<()> {
    // std::fs::rename can silently replace a directory created concurrently.
    let from = CString::new(temp.path().as_os_str().as_bytes())?;
    let to = CString::new(target.as_os_str().as_bytes())?;
    // SAFETY: both paths are valid C strings and the OS operation never replaces a target.
    let result = unsafe {
        #[cfg(target_os = "linux")]
        {
            libc::renameat2(
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        }
        #[cfg(target_os = "macos")]
        {
            libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL)
        }
    };
    if result != 0 {
        return Err(io::Error::last_os_error()).context("Could not publish a new directory");
    }
    let _ = temp.keep();
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    created_utc: String,
    edgeforager: String,
    files: BTreeMap<String, String>,
}
const MAX_MANIFEST: u64 = 64 << 20;

fn backup(output: Option<PathBuf>) -> Result<()> {
    let source =
        directory(&home()).context("No profile directory. Run edgeforager setup first.")?;
    let backups = source.join("backups");
    let output = match output {
        Some(path) => path,
        None => {
            if !backups.try_exists()? {
                fs::create_dir(&backups)?;
            }
            directory(&backups)?.join(format!("{}.efbackup", stamp()))
        }
    };
    let target = destination(&output)?;
    ensure!(
        !target.starts_with(&source) || target.parent() == Some(backups.as_path()),
        "Choose a destination outside the active profile or directly under its backups directory."
    );
    let _locks = data::lock(&source)?;
    let files = data::inventory(&source, false)?;
    ensure!(!files.is_empty(), "No settings or research to back up.");
    let tmp = tempfile::Builder::new()
        .prefix(".edgeforager-backup-")
        .tempdir_in(target.parent().unwrap())?;
    let folder = tmp.path().join("data");
    fs::create_dir(&folder)?;
    let mut manifest = Manifest {
        version: 1,
        created_utc: chrono::Utc::now().to_rfc3339(),
        edgeforager: env!("CARGO_PKG_VERSION").into(),
        files: BTreeMap::new(),
    };
    for name in files.keys() {
        data::transfer(&source, &folder, name).with_context(|| format!("Cannot back up {name}"))?;
        manifest
            .files
            .insert(name.clone(), sum(&folder.join(name))?);
    }
    ensure!(
        files == data::inventory(&source, false)?,
        "Research changed during backup. Stop writes and retry."
    );
    let raw = serde_json::to_vec_pretty(&manifest)?;
    ensure!(
        raw.len() as u64 <= MAX_MANIFEST,
        "Too many files for the manifest"
    );
    private_write(&tmp.path().join("manifest.json"), &raw)?;
    private_write(&tmp.path().join("manifest.sha256"), digest(&raw).as_bytes())?;
    publish(tmp, &target)?;
    println!("Saved {} files to {}", files.len(), target.display());
    println!(
        "Private, unencrypted research. Keep the directory secure. Model files and credentials from app settings are excluded."
    );
    Ok(())
}

fn latest() -> Result<PathBuf> {
    let root = directory(&home())?.join("backups");
    let mut paths = Vec::new();
    let generated = regex::Regex::new(r"^[0-9]{8}T[0-9]{15}Z-[0-9a-f]{32}\.efbackup$")?;
    for ent in
        fs::read_dir(directory(&root).context("No local backups. Specify a snapshot directory.")?)?
    {
        let ent = ent?;
        if ent.file_type()?.is_dir()
            && ent
                .file_name()
                .to_str()
                .is_some_and(|name| generated.is_match(name))
        {
            paths.push(ent.path());
        }
    }
    paths
        .into_iter()
        .max()
        .context("No local backups. Specify a snapshot directory.")
}

fn restore(archive: PathBuf, to: Option<PathBuf>) -> Result<()> {
    let archive = directory(&archive)?;
    let data_dir = directory(&archive.join("data"))?;
    let mut raw = Vec::new();
    regular(&archive.join("manifest.json"))?
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut raw)?;
    let mut expected = Vec::new();
    regular(&archive.join("manifest.sha256"))?
        .take(65)
        .read_to_end(&mut expected)?;
    ensure!(
        raw.len() as u64 <= MAX_MANIFEST && digest(&raw).as_bytes() == expected,
        "Invalid manifest checksum"
    );
    let manifest: Manifest = serde_json::from_slice(&raw).context("Invalid backup manifest")?;
    ensure!(
        manifest.version == 1 && !manifest.files.is_empty(),
        "Unsupported or empty backup"
    );
    // Never turn a path supplied by a manifest into a file operation.
    let files = data::inventory(&data_dir, true)?;
    ensure!(
        files.keys().eq(manifest.files.keys()),
        "Snapshot files differ from the manifest"
    );
    let active = std::path::absolute(home())?;
    let target =
        destination(&to.unwrap_or_else(|| {
            active.with_file_name(format!("edgeforager-restored-{}", stamp()))
        }))?;
    ensure!(
        !target.starts_with(&archive)
            && !target.starts_with(active.canonicalize().unwrap_or(active)),
        "Choose a new folder outside the archive and the active profile."
    );
    let tmp = tempfile::Builder::new()
        .prefix(".edgeforager-restore-")
        .tempdir_in(target.parent().unwrap())?;
    for name in files.keys() {
        ensure!(
            sum(&data_dir.join(name))? == manifest.files[name],
            "Checksum mismatch in {name}"
        );
        data::transfer(&data_dir, tmp.path(), name)
            .with_context(|| format!("Cannot recover {name}"))?;
    }
    ensure!(
        files == data::inventory(&data_dir, true)?,
        "Snapshot changed during restore"
    );
    let state = tmp.path().join("state");
    fs::create_dir_all(&state)?;
    private_write(&state.join("research-mode.json"), br#""stopped""#)?;
    publish(tmp, &target)?;
    println!(
        "Recovered {} files from {} into {}",
        files.len(),
        archive.display(),
        target.display()
    );
    println!("Your existing profile is unchanged. Research is stopped and alerts are local.");
    let path = target.to_string_lossy();
    println!("export EDGEFORAGER_HOME='{}'", path.replace('\'', "'\\''"));
    println!("edgeforager doctor");
    println!("edgeforager dashboard");
    Ok(())
}
