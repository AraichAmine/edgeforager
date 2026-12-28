# Back up and recover a research profile

[Getting started](getting-started.md) · [Research history](research-vault.md) · [Telegram pairing](telegram.md)

`backup`, `restore` and `rollback` work locally on Linux and Apple silicon analyst builds. Recovery always creates a **new profile** with research stopped and notifications set to local. Your current installation, active profile and any running watcher keep their existing settings. Rollback recovers profile data only. It does not change the installed binary.

## Make a snapshot

Stop research in Findings, wait for cleanup and finish any edits or imports. Close the dashboard to avoid concurrent writes. Run these commands in the same shell as the profile you want to preserve.

```bash
edgeforager backup
```

By default, the command creates a timestamped `.efbackup` directory in the selected profile’s `backups/` folder. The default profile is `$HOME/.edgeforager`. To save a copy elsewhere, choose an existing parent and a new directory name.

```bash
edgeforager backup --output "$HOME/research-before-upgrade.efbackup"
```

Copy the **entire directory**, including `data/`, `manifest.json` and `manifest.sha256`, to protected storage on another device. Keep modification times when copying so saved reports retain their original sort order. Backups remain until you remove them.

**Treat the snapshot as private, unencrypted data.** It can include research questions, holdings, notes and provider data. The app omits its credential stores and rejects common credential fields and patterns in research records. It cannot recognise every secret pasted into free text. Keep secrets out of notes and evidence. Use encrypted storage and restore only your own trusted snapshots. SHA-256 checks detect damage. Anyone able to replace the files and their checksums can create a different snapshot.

## Verify and restore

```bash
edgeforager restore "$HOME/research-before-upgrade.efbackup" --to "$HOME/research-recovered"
```

Omit `--to` for a new timestamped folder beside your current profile. The command verifies the file list and checksums, checks supported settings and database schemas, then publishes the new folder. It refuses existing destinations, including empty directories and links.

To inspect the recovered copy, use the export printed by the command. For the example above, run the following in a fresh terminal.

```bash
export EDGEFORAGER_HOME="$HOME/research-recovered"
edgeforager watch --dry-run
edgeforager doctor
edgeforager dashboard
```

Review recent findings, reports, schedules, provider permissions and the public request plan before enabling research. Reimport private positions and trading restrictions if you use them for scoring. Reconfigure any [custom model](private-model.md) and pair alerts again if needed. If your previous dashboard still occupies the default port, stop it first or choose another with `edgeforager dashboard --port 18897`.

The export applies to this terminal and its child processes. Set the profile explicitly in any other shell or service you want to switch. A scheduled service can continue running the original profile. Stop it before enabling the replacement to avoid duplicate scans.

## Roll back after a change

Run `edgeforager rollback` from the original profile to recover the latest local timestamped snapshot. For a specific snapshot, supply its path.

```bash
edgeforager rollback "$HOME/research-before-upgrade.efbackup" --to "$HOME/research-prior"
```

Both forms use the same verification and isolation as restore. Existing findings made after that snapshot stay in the current profile. The commands never merge two histories or rewrite an existing directory.

## What travels with a snapshot

| Included | Excluded or reset |
|---|---|
| Profile preferences, portfolio settings, mandate definitions, collection settings, working hours, edge and validation rules, selected providers | Telegram pairing and recipients, alert codes and queues, raw private order imports, model endpoint files, model downloads and local model paths |
| Saved findings, staged quotes, decision traces, delivery receipts, validation records, studies, memory, selected scan and collection logs, prediction movement records | Running processes, service definitions, temporary files, locks, schedules in progress, health counters and price baselines |
| Saved provider readings, news and warehouse data under the profile, including committed SQLite write-ahead log rows | External databases, arbitrary extra files, old backups, executable files and custom database tables |

An existing active worker or detected change during a snapshot stops the backup. Wait for writes to finish and retry. Each SQLite database is read in one transaction. Separate files and databases do not share a single transaction. Snapshot format 1 accepts JSON files and individual JSONL records up to 64 MiB and a manifest up to 64 MiB. If a check fails, keep the original data intact and inspect the reported file before trying again.
