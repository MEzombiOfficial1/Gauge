# Gauge

A small task manager for 64-bit Windows 10 and 11. Gauge uses a Windows 11 style sidebar on both systems, with the rounded frame and Fredoka One lettering from [Folio](https://github.com/MEzombiOfficial1/Folio).

[Download the installer](https://github.com/MEzombiOfficial1/Gauge/releases/download/v1.1.0/Gauge-1.1.0-x64.exe) · [Portable ZIP](https://github.com/MEzombiOfficial1/Gauge/releases/latest/download/Gauge-portable.zip)

Setup installs Gauge for your account and adds it to Start. For the portable version, extract the ZIP and open Gauge.exe. Both builds are unsigned. Windows Task Manager stays available.

## Finding a busy process

Click CPU or Memory to sort, then expand an app to see its processes. Space pauses the list so a row stays put while you inspect it. Right-click for file properties, priority, CPU affinity, efficiency mode and more. Ending a process or tree can discard unsaved work. Gauge checks the process creation time before making changes to guard against reused IDs.

Use Ctrl+F to search, Ctrl+N to run a task and F5 to refresh. Settings lets you change the start page, refresh interval, theme, row spacing and motion.

## What the numbers cover

- Performance shows CPU, memory, disks, network adapters and supported GPUs. Each graph keeps 60 samples. Network traffic is measured by adapter. Process I/O includes operations beyond physical disk access.
- App history counts CPU time, reads, writes and peak memory while Gauge is running. It resets on exit.
- Startup apps covers Run keys and Startup folders. Some packaged apps are only available in Windows Settings.
- Users groups processes by Windows session. The Session column in Details identifies the session, which can differ from the account running a process.
- Services uses the Windows Service Control Manager. Windows permissions apply to service, session and process controls.

Keep Windows Task Manager handy for wait chains and crash dumps.

## Building

Use a current stable Rust toolchain for Windows x64. The installer needs NSIS 3. Run these commands from the repository root.

```powershell
cargo test --release --locked
cargo build --release --locked
makensis setup.nsi
```

The executable is in `target/release/gauge.exe`. NSIS writes `Gauge-1.1.0-x64.exe` to the project root.

Gauge is MIT licensed. See [LICENSE](LICENSE), [third-party notices](THIRD_PARTY.txt) and the [Fredoka One license](assets/OFL.txt).

## Updates

Automatic updates check GitHub after startup and every five minutes. Turn them off in Settings or use **Check now** for a manual check. The app verifies the download size and SHA-256 digest against GitHub release metadata. Choose **Restart To Update** to apply a new version immediately or exit normally to apply it on close.

Include the standalone `Gauge.exe` alongside the installer in each stable GitHub release.
