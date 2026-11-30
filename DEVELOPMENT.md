# Alpaca Safety Switch Development Guide

> Note for AI/code assistants: read this file at the start of each session to follow project conventions.

## Project focus

- Target hardware: ESP32 WROOM-32.
- Network mode: Wi-Fi only to start and then migrate to TCP/IP over USB.
- Protocol target: ASCOM Alpaca `SafetyMonitor`.
- Primary shell for day-to-day development is Git Bash; PowerShell support remains available.

## Safety and backup practices

Before major refactors, create a local backup of key files.

PowerShell examples:

```powershell
$timestamp = Get-Date -Format "yyyyMMdd_HHmmss"
Copy-Item "src\main.rs" "src\main.rs.backup_$timestamp"
Copy-Item "README.md" "README.md.backup_$timestamp"
```

For broader work:

```powershell
$timestamp = Get-Date -Format "yyyyMMdd_HHmmss"
$backupDir = "backups\repo_backup_$timestamp"
New-Item -ItemType Directory -Path $backupDir | Out-Null
Copy-Item -Path "src","build.rs","README.md","DEVELOPMENT.md","Cargo.toml" -Destination $backupDir -Recurse
```

Restore:

```powershell
Copy-Item "src\main.rs.backup_YYYYMMDD_HHMMSS" "src\main.rs" -Force
```

Do not commit backup artifacts.

## Coding conventions

- Keep changes focused and minimal.
- Prefer explicit error propagation (`Result`, `?`) over silent fallback.
- Use existing patterns in `src/main.rs`:
  - shared state with `Arc<AtomicBool>` / `Arc<AtomicU32>`
  - Alpaca JSON envelope fields in all responses
  - explicit endpoint handlers with clear comments
- Add comments only for non-obvious logic.

## Alpaca/API behavior requirements

When modifying API behavior, preserve:

- UDP discovery listener on port `32227`
- HTTP server on port `11111`
- required management endpoints:
  - `/management/apiversions`
  - `/management/v1/description`
  - `/management/v1/configureddevices`
- required SafetyMonitor endpoints under `/api/v1/safetymonitor/0/`
  - `connected` (GET + PUT)
  - `issafe` (GET)
  - static metadata endpoints (`name`, `description`, `driverinfo`, `driverversion`, `interfaceversion`, `supportedactions`)
- response envelope fields:
  - `Value`, `ClientTransactionID`, `ServerTransactionID`, `ErrorNumber`, `ErrorMessage`

## Credentials and secrets

- Never hardcode Wi-Fi credentials in source.
- Keep secrets in `.env.local` only.
- `.env.local` must stay gitignored.
- Remember: credentials are compiled into firmware at build time.

## Verification steps

For code changes, run:

```
cargo check
```

For full device validation, run:

```
cargo run
```

Then verify:

- device connects to Wi-Fi,
- Alpaca discovery responds on UDP `32227`,
- N.I.N.A. can connect and read `issafe`,
- switch and LEDs track safe/unsafe state correctly.

## Commit hygiene

- Keep commits scoped to one change.
- Use clear commit messages describing what changed and why.
- Review `git status` before commit to avoid including local-only files (especially `.env.local` and backups).

## Versioning and publish script

Git Bash is fully supported for publishing. Use [publish.sh](C:/safety/publish.sh):

```bash
./publish.sh patch
./publish.sh minor
./publish.sh major
```

Dry-run mode in Git Bash:

```bash
./publish.sh patch --dry-run
```

PowerShell direct usage is still available via [publish.ps1](C:/safety/publish.ps1):

```powershell
.\publish.ps1 patch
.\publish.ps1 minor
.\publish.ps1 major
```

Dry-run mode:

```powershell
.\publish.ps1 patch -DryRun
```

What the script does:
- reads `[package].version` from `Cargo.toml`,
- bumps SemVer (`patch`, `minor`, or `major`),
- updates `Cargo.toml`,
- runs `git add Cargo.toml`,
- creates a commit,
- creates an annotated tag `vX.Y.Z`.
