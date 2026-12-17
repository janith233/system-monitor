use super::theme;
use crate::config::*;
use crate::monitors::{
    battery::{BatteryInfo, BatteryMonitor},
    cpu::{CpuInfo, get_cpu_info},
    gpu::{GpuMonitor, format_gpu_memory},
    hardware::{HardwareInfo, get_hardware_info, get_uptime},
    memory::{MemoryInfo, get_memory_info},
    network::{NetworkInfo, get_network_info},
    process::{ProcessInfo, get_process_info, refresh_processes},
    sensors::Sensors,
    storage::{DiskInfo, get_storage_info},
    system::{SystemInfo, get_system_info},
    temperature::{TemperatureInfo, TemperatureMonitor},
};
use eframe::egui::{self, Color32, Ui};
use egui_plot::{Line, Plot};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use sysinfo::{Disks, Networks, System};

const BLUE: Color32 = Color32::from_rgb(96, 165, 250);
const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
const PURPLE: Color32 = Color32::from_rgb(167, 139, 250);
const PAGES: [&str; 9] = [
    "Overview",
    "Performance",
    "Processes",
    "Storage",
    "Network",
    "Hardware",
    "Battery",
    "Temperatures",
    "GPU",
];

pub struct MonitorApp {
    sys: System,
    disks: Disks,
    networks: Networks,
    system: SystemInfo,
    cpu: CpuInfo,
    ram: MemoryInfo,
    hardware: HardwareInfo,
    drives: Vec<DiskInfo>,
    traffic: Vec<NetworkInfo>,
    tasks: Vec<ProcessInfo>,
    battery: Option<BatteryMonitor>,
    charge: Option<BatteryInfo>,
    native: Option<TemperatureMonitor>,
    temps: Vec<TemperatureInfo>,
    gpu: GpuMonitor,
    sensors: Sensors,
    cpu_history: VecDeque<f64>,
    ram_history: VecDeque<f64>,
    last: Instant,
    disk_at: Instant,
    tasks_at: Instant,
    freq_at: Instant,
    battery_at: Instant,
    temp_at: Instant,
    gpu_at: Instant,
    network_at: Instant,
    page: usize,
    selected: String,
}

fn due(last: &mut Instant, seconds: u64) -> bool {
    if last.elapsed() < Duration::from_secs(seconds) {
        return false;
    }
    *last = Instant::now();
    true
}

fn push(history: &mut VecDeque<f64>, v: f64) {
    if history.len() >= 60 {
        history.pop_front();
    }
    history.push_back(v);
}

fn bar(ui: &mut Ui, pct: f64, color: Color32) {
    if pct.is_finite() {
        ui.add(
            egui::ProgressBar::new((pct / 100.0).clamp(0.0, 1.0) as f32)
                .text(format!("{pct:.1}%"))
                .fill(color),
        );
    } else {
        ui.label("Unavailable");
    }
}

fn graph(
    ui: &mut Ui,
    id: &str,
    history: &VecDeque<f64>,
    interval: u64,
    color: Color32,
    percent: bool,
) {
    if history.len() < 2 {
        ui.small("Waiting for two samples…");
        return;
    }
    let points: Vec<[f64; 2]> = history
        .iter()
        .enumerate()
        .map(|(i, v)| [-((history.len() - 1 - i) as f64) * interval as f64, *v])
        .collect();
    let mut plot = Plot::new(id)
        .height(160.0)
        .allow_drag(false)
        .allow_zoom(false)
        .include_x(-59.0 * interval as f64)
        .include_x(0.0);
    if percent {
        plot = plot.include_y(0.0).include_y(100.0);
    }
    plot.show(ui, |p| {
        p.line(Line::new(id, points).color(color).width(2.0));
    });
    ui.small("Approximate seconds before latest sample");
}

impl MonitorApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_theme(&cc.egui_ctx);
        let mut sys = System::new().expect("System initialization");
        let disks = Disks::new_with_refreshed_list().expect("Disk initialization");
        let networks = Networks::new_with_refreshed_list().expect("Network initialization");
        sys.refresh_cpu_usage();
        sys.refresh_cpu_frequency();
        sys.refresh_memory();
        refresh_processes(&mut sys);
        let battery = BatteryMonitor::new();
        let native = TemperatureMonitor::new();
        let now = Instant::now();
        Self {
            cpu: get_cpu_info(&sys),
            ram: get_memory_info(&sys),
            hardware: get_hardware_info(&sys),
            system: get_system_info(),
            drives: get_storage_info(&disks),
            traffic: vec![],
            tasks: get_process_info(&sys),
            sys,
            disks,
            networks,
            charge: battery.as_ref().map(|b| b.get_info()),
            battery,
            temps: native.as_ref().map(|t| t.get_info()).unwrap_or_default(),
            native,
            gpu: GpuMonitor::new(),
            sensors: Sensors::new(),
            cpu_history: VecDeque::with_capacity(60),
            ram_history: VecDeque::with_capacity(60),
            last: now,
            disk_at: now,
            tasks_at: now,
            freq_at: now,
            battery_at: now,
            temp_at: now,
            gpu_at: now,
            network_at: now,
            page: 0,
            selected: "/intelcpu/0/temperature/18".into(),
        }
    }

    fn refresh(&mut self) {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        if due(&mut self.freq_at, HARDWARE_REFRESH_INTERVAL) {
            self.sys.refresh_cpu_frequency();
        }
        self.cpu = get_cpu_info(&self.sys);
        self.ram = get_memory_info(&self.sys);
        push(&mut self.cpu_history, self.cpu.usage as f64);
        push(&mut self.ram_history, self.ram.usage_percentage);
        self.networks.refresh(true);
        let secs = self.network_at.elapsed().as_secs_f64().max(f64::EPSILON);
        self.network_at = Instant::now();
        self.traffic = get_network_info(&self.networks, secs);
        if due(&mut self.disk_at, STORAGE_REFRESH_INTERVAL) {
            self.disks.refresh(true);
            self.drives = get_storage_info(&self.disks);
        }
        if due(&mut self.tasks_at, PROCESS_REFRESH_INTERVAL) {
            refresh_processes(&mut self.sys);
            self.tasks = get_process_info(&self.sys);
        }
        if due(&mut self.battery_at, BATTERY_REFRESH_INTERVAL) {
            if self.battery.is_none() {
                self.battery = BatteryMonitor::new();
            }
            self.charge = self.battery.as_mut().and_then(|b| b.refresh());
            if self.charge.is_none() {
                self.battery = None;
            }
        }
        if due(&mut self.temp_at, TEMPERATURE_REFRESH_INTERVAL)
            && let Some(t) = &mut self.native
        {
            self.temps = t.refresh();
        }
        if due(&mut self.gpu_at, GPU_REFRESH_INTERVAL) {
            self.gpu.refresh();
        }
    }

    fn system_info(&self, ui: &mut Ui) {
        ui.label(format!(
            "{} {}  ·  Kernel {}  ·  {}",
            self.system.os_name,
            self.system.os_version,
            self.system.kernel_version,
            self.system.host_name
        ));
        ui.label(format!(
            "Uptime {}  ·  Usable RAM {:.2} GiB",
            get_uptime(),
            self.ram.total
        ));
    }

    fn overview(&self, ui: &mut Ui) {
        self.system_info(ui);
        ui.group(|ui| {
            ui.strong(&self.hardware.cpu_brand);
            ui.label(format!("{} logical processors", self.cpu.logical_cores));
            bar(ui, self.cpu.usage as f64, BLUE);
            self.frequency(ui);
            if let Ok((_, values)) = self.sensors.live() {
                for r in values.iter().filter(|r| r.name.ends_with("· CPU Package")) {
                    if let Some(v) = r.value {
                        ui.label(format!("CPU package  {v:.2} {}", r.unit));
                    }
                }
            }
        });
        ui.group(|ui| {
            ui.heading("Memory");
            bar(ui, self.ram.usage_percentage, PURPLE);
            ui.label(format!(
                "{:.2} / {:.2} GiB used  ·  {:.2} GiB available",
                self.ram.used, self.ram.total, self.ram.available
            ));
            ui.label(format!(
                "Swap {:.2} / {:.2} GiB",
                self.ram.used_swap, self.ram.total_swap
            ));
        });
        for g in self.gpu.get_info() {
            ui.group(|ui| {
                ui.strong(&g.name);
                if let Some(v) = g.utilization {
                    bar(ui, v, GREEN);
                } else {
                    ui.label("GPU utilization unavailable");
                }
                ui.label(format!(
                    "Shared memory {}",
                    g.shared_usage
                        .map(format_gpu_memory)
                        .unwrap_or_else(|| "unavailable".into())
                ));
            });
        }
        if self.charge.is_some() {
            self.battery_page(ui, true);
        }
        self.storage(ui);
    }

    fn frequency(&self, ui: &mut Ui) {
        if self.cpu.average_frequency > 0 {
            ui.label(format!(
                "Reported frequency {:.2} GHz",
                self.cpu.average_frequency as f64 / 1000.0
            ));
        } else {
            ui.label("Reported frequency unavailable");
        }
    }

    fn storage(&self, ui: &mut Ui) {
        for d in &self.drives {
            ui.group(|ui| {
                ui.strong(format!("Drive {}", d.name));
                bar(ui, d.usage_percentage, BLUE);
                ui.label(format!(
                    "{:.2} / {:.2} GiB used  ·  {:.2} GiB free",
                    d.used, d.total, d.available
                ));
            });
        }
    }

    fn hardware_page(&self, ui: &mut Ui) {
        self.system_info(ui);
        ui.heading(&self.hardware.cpu_brand);
        ui.label(format!(
            "{}  ·  {}  ·  Physical cores {}  ·  Logical processors {}",
            self.hardware.cpu_vendor,
            self.hardware.architecture,
            self.hardware
                .physical_cores
                .map(|v| v.to_string())
                .unwrap_or_else(|| "unknown".into()),
            self.hardware.logical_cores
        ));
        self.frequency(ui);
        for g in self.gpu.get_info() {
            ui.label(format!(
                "{} ({})  ·  Dedicated {}  ·  Shared {}",
                g.name,
                g.manufacturer,
                format_gpu_memory(g.dedicated_memory),
                format_gpu_memory(g.shared_memory)
            ));
        }
        ui.heading("Logical processors");
        egui::Grid::new("cores").num_columns(2).show(ui, |ui| {
            for (i, c) in self.cpu.cores.iter().enumerate() {
                ui.vertical(|ui| {
                    let freq = if c.frequency > 0 {
                        format!("{} MHz", c.frequency)
                    } else {
                        "—".into()
                    };
                    ui.label(format!("CPU {}  ·  {freq}", c.index));
                    ui.add(
                        egui::ProgressBar::new(c.usage / 100.0)
                            .desired_width(210.0)
                            .show_percentage()
                            .fill(BLUE),
                    );
                });
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    }

    fn battery_page(&self, ui: &mut Ui, brief: bool) {
        let Some(b) = &self.charge else {
            ui.label("Battery unavailable. Retrying automatically.");
            return;
        };
        ui.group(|ui| {
            ui.strong(format!("Battery  ·  {}", b.state));
            let color = if b.percentage <= 20.0 {
                Color32::RED
            } else if b.percentage <= 40.0 {
                Color32::YELLOW
            } else {
                GREEN
            };
            if (0.0..=100.0).contains(&b.percentage) {
                bar(ui, b.percentage as f64, color);
            } else {
                ui.label("Charge unavailable");
            }
            if let Some(h) = b.health.filter(|h| h.is_finite()) {
                ui.label(format!(
                    "Health {h:.2}%  ·  Estimated wear {:.2}%",
                    (100.0 - h).max(0.0)
                ));
                if !brief {
                    bar(
                        ui,
                        h as f64,
                        if h >= 80.0 { GREEN } else { Color32::YELLOW },
                    );
                }
            } else {
                ui.label("Health unavailable");
            }
            if brief {
                return;
            }
            let label = match b.state.as_str() {
                "Charging" => "Time to full",
                "Discharging" => "Time remaining",
                _ => "Estimated time",
            };
            ui.label(format!(
                "{label}  {}",
                b.time_remaining.as_deref().unwrap_or("Unavailable")
            ));
            for (name, value, unit) in [
                ("Design capacity", b.design_capacity, "Wh"),
                ("Full charge", b.full_capacity, "Wh"),
                ("Current energy", b.current_energy, "Wh"),
                ("Voltage", b.voltage, "V"),
                ("Power rate", b.power_rate, "W"),
            ] {
                if value.is_finite()
                    && (value > 0.0 || unit == "W" || (name == "Current energy" && value == 0.0))
                {
                    ui.label(format!("{name}  {value:.2} {unit}"));
                } else {
                    ui.label(format!("{name} unavailable"));
                }
            }
            ui.label(format!(
                "Cycle count  {}",
                b.cycle_count
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "Unavailable".into())
            ));
        });
    }

    fn thermal(&mut self, ui: &mut Ui) {
        match self.sensors.live() {
            Err(reason) => {
                ui.colored_label(Color32::YELLOW, reason);
            }
            Ok((stamp, rows)) => {
                ui.label(format!("LibreHardwareMonitor  ·  Logged {stamp}"));
                ui.small("Select a sensor to plot its latest 60 observed samples. Min and max cover this window.");
                if !rows.iter().any(|r| r.id == self.selected) {
                    self.selected = rows[0].id.clone();
                }
                if let Some(r) = rows.iter().find(|r| r.id == self.selected) {
                    ui.heading(format!("{}  ({})", r.name, r.unit));
                    if r.value.is_some() {
                        graph(
                            ui,
                            &r.name,
                            &r.history,
                            TEMPERATURE_REFRESH_INTERVAL,
                            BLUE,
                            false,
                        );
                    } else {
                        ui.label("No current reading");
                    }
                }
                for (unit, title) in [
                    ("°C", "Temperatures"),
                    ("W", "Power"),
                    ("MHz", "Clocks"),
                    ("RPM", "Fans"),
                ] {
                    if !rows.iter().any(|r| r.unit == unit) {
                        ui.label(format!("{title} unavailable in CSV"));
                        continue;
                    }
                    ui.separator();
                    ui.strong(format!("{title} ({unit})"));
                    egui::Grid::new(("sensor_table", unit))
                        .striped(true)
                        .show(ui, |ui| {
                            for col in ["Sensor", "Current", "Min", "Max"] {
                                ui.strong(col);
                            }
                            ui.end_row();
                            for r in rows.iter().filter(|r| r.unit == unit) {
                                if ui
                                    .selectable_label(self.selected == r.id, &r.name)
                                    .on_hover_text(&r.id)
                                    .clicked()
                                {
                                    self.selected = r.id.clone();
                                }
                                for v in [
                                    r.value,
                                    r.history.iter().copied().reduce(f64::min),
                                    r.history.iter().copied().reduce(f64::max),
                                ] {
                                    ui.monospace(
                                        v.map(|v| format!("{v:.2}")).unwrap_or_else(|| "—".into()),
                                    );
                                }
                                ui.end_row();
                            }
                        });
                }
            }
        }
        if !self.temps.is_empty() {
            ui.heading("Native sensors");
        }
        for t in &self.temps {
            ui.strong(&t.label);
            if let Some(v) = t.temperature.filter(|v| v.is_finite()) {
                ui.label(format!("{v:.1} °C"));
                if let Some(limit) = t.critical.filter(|x| x.is_finite() && *x > 0.0) {
                    ui.label(format!("Reported critical threshold {limit:.1} °C"));
                    if v >= limit {
                        ui.colored_label(Color32::RED, "Reported critical threshold reached");
                    }
                }
            } else {
                ui.label("Temperature unavailable");
            }
        }
    }

    fn graphics(&self, ui: &mut Ui, brief: bool) {
        if self.gpu.get_info().is_empty() {
            ui.label("No graphics adapter detected");
        }
        for (i, g) in self.gpu.get_info().iter().enumerate() {
            ui.heading(format!("GPU {i} · {} ({})", g.name, g.manufacturer));
            if let Some(v) = g.utilization {
                bar(ui, v, GREEN);
                graph(
                    ui,
                    &format!("gpu{i}"),
                    &g.history,
                    GPU_REFRESH_INTERVAL,
                    GREEN,
                    true,
                );
            } else {
                ui.label("GPU utilization unavailable");
            }
            if brief {
                continue;
            }
            for (label, used, capacity, color) in [
                ("Dedicated", g.dedicated_usage, g.dedicated_memory, PURPLE),
                ("Shared", g.shared_usage, g.shared_memory, BLUE),
            ] {
                ui.label(format!(
                    "{label} memory  {} / {}",
                    used.map(format_gpu_memory)
                        .unwrap_or_else(|| "Unavailable".into()),
                    format_gpu_memory(capacity)
                ));
                if let Some(bytes) = used.filter(|_| capacity > 0) {
                    bar(ui, 100.0 * bytes as f64 / capacity as f64, color);
                }
            }
        }
        if !brief {
            ui.separator();
            ui.strong("GPU sensors from CSV (separate from adapter numbering)");
            for unit in ["°C", "MHz", "W"] {
                let mut found = false;
                if let Ok((_, rows)) = self.sensors.live() {
                    for r in rows
                        .iter()
                        .filter(|r| r.id.starts_with("/gpu") && r.unit == unit)
                    {
                        if let Some(v) = r.value {
                            ui.label(format!("{}  {v:.2} {unit}", r.name));
                            found = true;
                        }
                    }
                }
                if !found {
                    ui.label(format!("GPU reading ({unit}) unavailable"));
                }
            }
        }
    }
}

impl eframe::App for MonitorApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.sensors.poll();
        if due(&mut self.last, REFRESH_INTERVAL) {
            self.refresh();
        }
        ui.ctx().request_repaint_after(
            Duration::from_secs(REFRESH_INTERVAL).saturating_sub(self.last.elapsed()),
        );
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("System Monitor");
            ui.horizontal_wrapped(|ui| {
                for (i, name) in PAGES.iter().enumerate() {
                    ui.selectable_value(&mut self.page, i, *name);
                }
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt(self.page)
                .show(ui, |ui| {
                    ui.heading(PAGES[self.page]);
                    match self.page {
                        0 => self.overview(ui),
                        1 => {
                            ui.label(format!("CPU  {:.2}%", self.cpu.usage));
                            graph(ui, "CPU", &self.cpu_history, REFRESH_INTERVAL, BLUE, true);
                            ui.label(format!("Memory  {:.2}%", self.ram.usage_percentage));
                            graph(ui, "RAM", &self.ram_history, REFRESH_INTERVAL, PURPLE, true);
                            self.graphics(ui, true);
                        }
                        2 => {
                            ui.label("Top processes by RAM");
                            egui::Grid::new("tasks").striped(true).show(ui, |ui| {
                                for name in ["PID", "Process", "CPU %", "RAM MiB"] {
                                    ui.strong(name);
                                }
                                ui.end_row();
                                for p in &self.tasks {
                                    ui.label(p.pid.to_string());
                                    ui.label(&p.name);
                                    ui.label(format!(
                                        "{:.2}",
                                        p.cpu_usage / self.cpu.logical_cores.max(1) as f32
                                    ));
                                    ui.label(format!("{:.2}", p.memory_usage));
                                    ui.end_row();
                                }
                            });
                        }
                        3 => self.storage(ui),
                        4 => {
                            if self.traffic.is_empty() {
                                ui.label("Waiting for network data");
                            }
                            for n in &self.traffic {
                                ui.strong(&n.interface);
                                ui.label(format!(
                                    "Download {:.2} KiB/s    Upload {:.2} KiB/s",
                                    n.download_speed, n.upload_speed
                                ));
                            }
                        }
                        5 => self.hardware_page(ui),
                        6 => self.battery_page(ui, false),
                        7 => self.thermal(ui),
                        _ => self.graphics(ui, false),
                    }
                });
        });
    }
}
