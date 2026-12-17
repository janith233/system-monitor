# System Monitor

A native Windows resource monitor written in Rust. Track CPU, memory and GPU use over time, see which processes use the most RAM, or run a compact dashboard in your terminal.

![Intel Arc GPU utilization history and dedicated and shared memory readings](docs/screenshots/gpu.webp)

[Quick start](#quick-start) · [Features](#features) · [Architecture](#architecture) · [Benchmarks](#benchmarks) · [Roadmap](#roadmap)

## Quick start

Use Windows 11 with Git, a stable [Rust MSVC toolchain](https://rustup.rs/), and the Microsoft C++ Build Tools with a Windows SDK. The GPU module uses Windows APIs, so the current project targets Windows in both modes.

Run these commands in PowerShell.

```powershell
git clone https://github.com/janith233/system-monitor.git
cd system-monitor
cargo run --locked --release
```

The first build downloads and compiles the dependencies. Once the desktop window opens, select **Performance** and wait a few seconds for the graphs to fill. To try the terminal dashboard, close the window and run the same executable with the CLI flag.

```powershell
.\target\release\system-monitor.exe --cli
```

Press **Ctrl+C** to exit the terminal dashboard. Omit the flag to reopen the desktop app.

## Features

| Desktop view | What you can check |
| --- | --- |
| Overview | CPU, RAM, swap, graphics, battery and drive usage |
| Performance | Rolling utilization graphs for CPU, memory and available GPUs |
| Processes | The five processes using the most RAM, with PID and CPU usage |
| Storage | Used, free and total space per drive |
| Network | Download and upload rates per network interface in KiB/s |
| Hardware | CPU model, physical cores, logical processor activity, reported frequencies and uptime |
| Battery | Charge, power rate, voltage and estimated health from full-charge and design capacities |
| Temperatures | Sensor readings and critical thresholds when Windows exposes them |
| GPU | Adapter details, busiest-engine utilization and separate dedicated and shared memory readings |

The CLI covers CPU, memory, storage, network and top processes. Battery, temperature and GPU views are currently desktop features.

<details>
<summary>Hardware and battery screenshots</summary>

### Logical processor activity

![Hardware page with processor details and 22 logical processor readings](docs/screenshots/hardware.webp)

### Battery capacity and health

![Battery page showing charge level, full-charge capacity and estimated health](docs/screenshots/battery.webp)

These screenshots come from earlier development builds. The available tabs and sensor readings can vary by build and hardware.

</details>

## Architecture

Both interfaces reuse the monitoring modules. Each interface schedules its own refreshes.

```text
src/main.rs
├── Desktop → gui/app.rs + gui/theme.rs
└── --cli   → cli.rs + dashboard.rs

Shared modules in src/monitors/
├── system, hardware, cpu, memory, process, storage, network
├── battery, temperature
└── gpu → DXGI adapter enumeration + Windows PDH counters
```

The desktop interface uses **egui**, **eframe** and **egui_plot**. The CLI uses **crossterm**. The monitoring modules use **sysinfo**, **battery** and the **windows** crate.

### Sampling and memory use

The desktop app keeps up to 60 readings per utilization graph. When the history is full, the oldest sample is removed before the next one is stored. This bounds the graph history even during long sessions.

| Nominal interval | Desktop readings |
| --- | --- |
| 1 second | CPU utilization, RAM and network throughput |
| 2 seconds | GPU utilization and memory |
| 3 seconds | Processes |
| 5 seconds | Reported CPU frequency and temperature sensors |
| 10 seconds | Battery and storage |

Intervals are configured in [src/config.rs](src/config.rs). Graph times are approximate because collection and rendering take time.

## Benchmarks

An early **Phase 4 release build** produced the following snapshot on a Windows 11 laptop with an Intel Core Ultra 7 155H and 16 GB RAM.

| Measurement | Observed value |
| --- | ---: |
| Application CPU usage in Task Manager | 0.1% |
| Application memory in Task Manager | 31.1 MB |
| Release executable size | 6.55 MiB |

These readings predate the advanced GPU and battery integrations. They describe one observation and do not establish sustained usage or current-build performance. See [benchmark notes](benchmarks.md).

To measure your own build, run the desktop app in release mode, check the system-monitor process in Task Manager, and use PowerShell to measure the executable.

```powershell
"{0:N2} MiB" -f ((Get-Item .\target\release\system-monitor.exe).Length / 1MB)
```

## Hardware limitations

- Windows may expose no usable temperature sensors. The native provider returned no readings on the development laptop.
- GPU counters depend on the graphics driver. The utilization estimate uses the busiest detected engine and may differ from Task Manager. Runtime testing so far covers one Intel Arc adapter.
- Battery cycle count and remaining time depend on the firmware. Reported CPU frequencies can differ from instantaneous effective clock speeds.

## Development

```powershell
cargo fmt --check
cargo check --locked
cargo clippy --locked
cargo test --locked
```

## Roadmap

- [x] Terminal dashboard and native desktop interface
- [x] Per-processor utilization, battery statistics and Windows GPU monitoring
- [ ] Integrate optional LibreHardwareMonitor CSV readings and detect stale logs
- [ ] Add process search, sorting and management
- [ ] Refine the desktop layout and benchmark sustained resource use
- [ ] Package a Windows installer and publish a GitHub release

## Author

[Janith Priyankara](https://github.com/janith233)
