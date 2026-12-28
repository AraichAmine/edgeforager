//! Resource admission and stop checks. Only the managed child is stopped.
use anyhow::{Result, ensure};
use serde_json::{Value as V, json};
use std::{
    process::Child,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

#[cfg(target_os = "linux")]
use std::{fs, path::Path, process::Stdio};

#[cfg(any(target_os = "macos", test))]
fn mac_memory(total: u64, stats: &str) -> Option<(u64, u64)> {
    let page_size: u64 = stats
        .lines()
        .next()?
        .split_once("page size of ")?
        .1
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let pages = |label: &str| -> Option<u64> {
        stats
            .lines()
            .find_map(|line| line.strip_prefix(label))?
            .trim()
            .trim_end_matches('.')
            .parse()
            .ok()
    };
    // vm_stat reports page counts. Do not count speculative pages twice.
    let available = pages("Pages free:")?
        .checked_add(pages("Pages inactive:")?)?
        .checked_mul(page_size)?;
    (total > 0 && page_size > 0 && available <= total).then_some((total, available))
}

#[cfg(target_os = "macos")]
fn memory() -> Option<(u64, u64)> {
    let read = |cmd: &str, args: &[&str]| {
        let out = std::process::Command::new(cmd)
            .args(args)
            .env("LC_ALL", "C")
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8(out.stdout).ok())
            .flatten()
    };
    let total = read("/usr/sbin/sysctl", &["-n", "hw.memsize"])?
        .trim()
        .parse()
        .ok()?;
    mac_memory(total, &read("/usr/bin/vm_stat", &[])?)
}

#[test]
fn mac_memory_uses_the_reported_page_size_and_rejects_invalid_stats() {
    let stats = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:  12.\nPages inactive:  10.\nPages speculative:  5.";
    assert_eq!(mac_memory(1 << 30, stats), Some((1 << 30, 22 * 16384)));
    assert_eq!(mac_memory(1, stats), None);
    assert_eq!(mac_memory(1 << 30, "Pages free: 12."), None);
}

#[cfg(target_os = "linux")]
fn memory() -> Option<(u64, u64)> {
    let mem = fs::read_to_string("/proc/meminfo").ok()?;
    let read = |name: &str| {
        let mut parts = mem
            .lines()
            .find(|line| line.starts_with(name))?
            .split_whitespace();
        let value = parts.nth(1)?.parse::<u64>().ok()?.checked_mul(1024)?;
        (parts.next()? == "kB").then_some(value)
    };
    let (mut total, mut avail) = (read("MemTotal:")?, read("MemAvailable:")?);
    if total == 0 || avail > total {
        return None;
    }
    let root = Path::new("/sys/fs/cgroup");
    if root.join("cgroup.controllers").is_file() {
        let cg = fs::read_to_string("/proc/self/cgroup").ok()?;
        let group = cg
            .lines()
            .find_map(|s| s.strip_prefix("0::/"))
            .unwrap_or("");
        let mut dir = root.join(group);
        if group.contains("..") || !dir.starts_with(root) {
            dir = root.to_owned();
        }
        loop {
            for key in ["memory.max", "memory.high"] {
                let path = dir.join(key);
                if !path.exists() {
                    continue;
                }
                let val = fs::read_to_string(path).ok()?;
                if val.trim() == "max" {
                    continue;
                }
                let limit = val.trim().parse::<u64>().ok()?;
                let current = fs::read_to_string(dir.join("memory.current"))
                    .ok()?
                    .trim()
                    .parse::<u64>()
                    .ok()?;
                total = total.min(limit);
                avail = avail.min(limit.saturating_sub(current));
            }
            if dir == root || !dir.pop() {
                break;
            }
        }
    }
    Some((total, avail))
}
pub(crate) const TEMPERATURE_LIMIT: &str = "Temperature reached the application limit";

pub(super) fn reason(sample: &V, reserve: u64, start: bool) -> Option<&'static str> {
    if sample["supported"] != true {
        return None;
    }
    if sample["memory_available_bytes"].as_u64().unwrap_or(0)
        <= sample["memory_floor_bytes"]
            .as_u64()?
            .saturating_add(reserve)
    {
        return Some("Not enough available memory for this model and the system reserve");
    }
    if start && sample["dgx_spark"] == true && sample["gpu_temperature_c"].is_null() {
        return Some("DGX Spark GPU temperature unavailable");
    }
    let margin = if start { 5.0 } else { 0.0 };
    for (field, limit) in [("gpu_temperature_c", 80.), ("thermal_temperature_c", 85.)] {
        if sample[field].as_f64().is_some_and(|v| v >= limit - margin) {
            return Some(TEMPERATURE_LIMIT);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn sensors() -> (bool, Vec<f64>, Vec<f64>) {
    (false, vec![], vec![])
}

#[cfg(target_os = "linux")]
fn sensors() -> (bool, Vec<f64>, Vec<f64>) {
    let mut dgx = ["/sys/class/dmi/id/product_name", "/proc/device-tree/model"]
        .iter()
        .any(|p| {
            fs::read_to_string(p)
                .unwrap_or_default()
                .to_ascii_lowercase()
                .replace('_', " ")
                .contains("dgx spark")
        });
    let mut gpu = vec![];
    if let Ok(out) = super::clean(crate::TIMEOUT)
        .args([
            "2",
            "nvidia-smi",
            "--query-gpu=name,temperature.gpu",
            "--format=csv,noheader,nounits",
        ])
        .stderr(Stdio::null())
        .output()
        && out.status.success()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            dgx |= line.to_ascii_uppercase().contains("GB10");
            if let Some(temp) = line
                .rsplit_once(',')
                .and_then(|p| p.1.trim().parse::<f64>().ok())
                .filter(|v| (-20.0..=150.0).contains(v))
            {
                gpu.push(temp)
            } else {
                gpu.clear();
                break;
            }
        }
    }
    let zones = fs::read_dir("/sys/class/thermal")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|p| p.file_name().to_string_lossy().starts_with("thermal_zone"))
        .filter_map(|p| {
            fs::read_to_string(p.path().join("temp"))
                .ok()?
                .trim()
                .parse::<f64>()
                .ok()
        })
        .map(|d| d / 1000.)
        .filter(|d| (-20.0..=150.0).contains(d))
        .collect::<Vec<_>>();
    (dgx, gpu, zones)
}

#[cfg(target_os = "macos")]
fn pressure_level() -> Option<u32> {
    let output = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "kern.memorystatus_vm_pressure_level"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .parse()
        .ok()
}

#[cfg(any(target_os = "macos", test))]
const GIB: u64 = 1 << 30;

#[cfg(any(target_os = "macos", test))]
fn mac_endpoint(mut sample: V, pressure: Option<u32>, start: bool) -> V {
    // Operator servers can themselves be local. Count their current footprint
    // through vm_stat and keep watching pressure as sandbox workers start.
    let total = sample["memory_total_bytes"].as_u64().unwrap_or(0);
    // Without pressure telemetry retain the original system floor.
    if pressure.is_some() && total > 0 {
        sample["memory_floor_bytes"] = json!((2 * GIB).max(total.div_ceil(10)));
    }
    let floor = sample["memory_floor_bytes"].as_u64().unwrap_or(8 * GIB);
    let startup = floor.saturating_add(GIB);
    sample["memory_start_bytes"] = json!(startup);
    sample["memory_pressure_level"] = json!(pressure);
    sample["memory_route"] = json!("external-openai");

    let available = sample["memory_available_bytes"].as_u64();
    let required = if start { startup } else { floor };
    // kern.memorystatus_vm_pressure_level reports 1 for normal pressure.
    // Always stop on warning, critical or an unrecognized level.
    let elevated = pressure.is_some_and(|p| p != 1);
    let why = if elevated || available.unwrap_or(0) <= required {
        let amount = available.map_or_else(
            || "unknown".into(),
            |n| format!("{:.2} GiB", n as f64 / GIB as f64),
        );
        let problem = if elevated {
            "Elevated macOS memory pressure"
        } else {
            "Not enough available memory"
        };
        Some(format!(
            "{problem} for external-openai ({amount} available, more than {:.2} GiB and normal pressure required). Close memory-heavy apps and retry edgeforager resources.",
            required as f64 / GIB as f64
        ))
    } else {
        reason(&sample, 0, start).map(str::to_owned)
    };
    sample["safe_to_start"] = json!(why.is_none());
    sample["reason"] = json!(why);
    sample
}

pub(crate) fn for_model(sample: V, spec: &V) -> V {
    #[cfg(target_os = "macos")]
    if spec["backend"] == "external-openai" {
        return mac_endpoint(sample, pressure_level(), true);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = spec;
    sample
}

pub fn resources() -> Result<V> {
    let mem = memory();
    let floor = (8 << 30).max(mem.map_or(0, |m| m.0.div_ceil(10)));
    let (dgx, gpu, zones) = sensors();
    let warnings = if gpu.is_empty() && zones.is_empty() {
        vec!["No temperature sensors available."]
    } else {
        vec![]
    };
    let mut sample = json!({
        "supported":true,"dgx_spark":dgx,
        "memory_total_bytes":mem.map(|m|m.0),"memory_available_bytes":mem.map(|m|m.1),
        "memory_floor_bytes":floor,"gpu_temperature_c":gpu.iter().copied().reduce(f64::max),
        "gpu_sensors":gpu.len(),"thermal_temperature_c":zones.iter().copied().reduce(f64::max),
        "thermal_sensors":zones.len(),"warnings":warnings,
        "limits":{"gpu_c":80,"thermal_c":85,"startup_margin_c":5,"interval_seconds":3}
    });
    let why = reason(&sample, 0, true);
    sample["reason"] = json!(why);
    sample["safe_to_start"] = json!(why.is_none());
    Ok(sample)
}
fn running_alarm(initial: &V) -> Option<String> {
    // A transient sysfs read failure or nvidia-smi timeout must be confirmed
    // immediately. Never retry a measured temperature or memory violation.
    for _ in 0..2 {
        let Ok(sample) = resources() else {
            return Some("Resource monitoring failed".into());
        };
        #[cfg(target_os = "macos")]
        if initial["memory_route"] == "external-openai" {
            return mac_endpoint(sample, pressure_level(), false)["reason"]
                .as_str()
                .map(str::to_owned);
        }
        if let Some(why) = reason(&sample, 0, false) {
            return Some(why.into());
        }
        let missing = initial["dgx_spark"] == true
            && ["gpu_sensors", "thermal_sensors"]
                .iter()
                .any(|k| sample[k].as_u64() < initial[k].as_u64());
        if !missing {
            return None;
        }
    }
    Some("DGX temperature sensor disappeared".into())
}
pub(super) struct Guard {
    child: Arc<Mutex<Option<Child>>>,
    trip: Arc<Mutex<Option<String>>>,
    stop: mpsc::Sender<()>,
    thread: Option<thread::JoinHandle<()>>,
}
fn unload(child: &Mutex<Option<Child>>) {
    if let Some(mut p) = child.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = p.kill();
        let _ = p.wait();
    }
}
impl Guard {
    pub fn new(spec: &V, reserve: u64) -> Result<Self> {
        let initial = for_model(resources()?, spec);
        if initial["memory_route"] == "external-openai"
            && let Some(why) = initial["reason"].as_str()
        {
            anyhow::bail!("{why}");
        }
        if let Some(why) = reason(&initial, reserve, true) {
            anyhow::bail!(why);
        }
        let child = Arc::new(Mutex::new(None));
        let trip = Arc::new(Mutex::new(None));
        let (stop, rx) = mpsc::channel();
        let (model, alarm) = (child.clone(), trip.clone());
        let thread = thread::Builder::new()
            .name("model-guard".into())
            .spawn(move || {
                while matches!(
                    rx.recv_timeout(Duration::from_secs(3)),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    let why = if crate::stopping() {
                        Some("Model session interrupted".into())
                    } else {
                        running_alarm(&initial)
                    };
                    if why.is_some() {
                        *alarm.lock().unwrap_or_else(|e| e.into_inner()) = why;
                        unload(&model);
                        break;
                    }
                }
            })?;
        Ok(Self {
            child,
            trip,
            stop,
            thread: Some(thread),
        })
    }
    pub fn attach(&self, p: Child) -> Result<()> {
        *self.child.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
        self.check()
    }
    pub fn check(&self) -> Result<()> {
        ensure!(!crate::stopping(), "Model session interrupted");
        if let Some(why) = self
            .trip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_deref()
        {
            anyhow::bail!("{why}");
        }
        if let Some(p) = self
            .child
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            ensure!(p.try_wait()?.is_none(), "Managed llama-server stopped");
        }
        Ok(())
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        unload(&self.child);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[test]
fn admission_reserves_memory_and_cooling_margin() {
    let mut s = json!({"supported":true,"memory_available_bytes":100,"memory_floor_bytes":10,"gpu_temperature_c":75});
    assert!(reason(&s, 0, true).is_some());
    assert!(reason(&s, 0, false).is_none());
    s["gpu_temperature_c"] = json!(74);
    assert!(reason(&s, 90, true).is_some());
    assert!(reason(&s, 89, true).is_none());
}

#[test]
fn mac_endpoint_reserves_sandbox_headroom_and_enforces_runtime_floor() {
    let sample = |available: u64| {
        json!({"supported":true,"memory_total_bytes":16*GIB,
        "memory_available_bytes":available,"memory_floor_bytes":8*GIB})
    };
    let blocked = mac_endpoint(sample(3 * GIB), Some(1), true);
    assert_eq!(blocked["safe_to_start"], false);
    let why = blocked["reason"].as_str().unwrap();
    for detail in [
        "external-openai",
        "3.00 GiB available",
        "3.00 GiB and normal pressure required",
        "edgeforager resources",
    ] {
        assert!(why.contains(detail), "{why}");
    }
    let admitted = mac_endpoint(sample(3 * GIB + 1), Some(1), true);
    assert_eq!(admitted["safe_to_start"], true);
    assert_eq!(admitted["memory_start_bytes"], 3 * GIB);
    assert_eq!(admitted["memory_floor_bytes"], 2 * GIB);
    assert!(mac_endpoint(sample(2 * GIB + 1), Some(1), false)["reason"].is_null());
    assert!(mac_endpoint(sample(2 * GIB), Some(1), false)["reason"].is_string());
    let local = for_model(sample(5 * GIB), &json!({"backend":"llama-server"}));
    assert_eq!(local["memory_floor_bytes"], 8 * GIB);
    assert!(reason(&local, 0, false).is_some());
    assert!(reason(&sample(12 * GIB), 4 * GIB, true).is_some());
    assert!(reason(&sample(12 * GIB + 1), 4 * GIB, true).is_none());
}

#[test]
fn mac_endpoint_requires_normal_pressure_and_valid_memory_samples() {
    let mut s = json!({"supported":true,"memory_total_bytes":64*GIB,
        "memory_floor_bytes":8*GIB,"memory_available_bytes":12*GIB});
    for p in [0, 2, 4, 8] {
        for start in [true, false] {
            let r = mac_endpoint(s.clone(), Some(p), start);
            assert!(r["reason"].as_str().unwrap().contains("pressure"));
        }
    }
    let normal = mac_endpoint(s.clone(), Some(1), true);
    assert_eq!(normal["memory_floor_bytes"], (64 * GIB).div_ceil(10));
    s["memory_available_bytes"] = json!(7 * GIB);
    assert_eq!(
        mac_endpoint(s.clone(), None, false)["memory_floor_bytes"],
        8 * GIB
    );
    assert!(mac_endpoint(s.clone(), None, false)["reason"].is_string());
    s["memory_available_bytes"] = V::Null;
    assert!(mac_endpoint(s, Some(1), false)["reason"].is_string());
}
