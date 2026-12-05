use std::collections::VecDeque;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_plot::{Line, Plot};

use sysinfo::{Disks, Networks, System};

use crate::config::{
    BATTERY_REFRESH_INTERVAL, GPU_REFRESH_INTERVAL, HARDWARE_REFRESH_INTERVAL,
    PROCESS_REFRESH_INTERVAL, REFRESH_INTERVAL, STORAGE_REFRESH_INTERVAL,
    TEMPERATURE_REFRESH_INTERVAL,
};

use crate::monitors::{
    battery::{BatteryInfo, BatteryMonitor},
    cpu::{CpuInfo, get_cpu_info},
    gpu::{GpuMonitor, format_gpu_memory},
    hardware::{HardwareInfo, get_hardware_info, get_uptime},
    memory::{MemoryInfo, get_memory_info},
    network::{NetworkInfo, get_network_info},
    process::{ProcessInfo, get_process_info, refresh_processes},
    storage::{DiskInfo, get_storage_info},
    system::{SystemInfo, get_system_info},
    temperature::{TemperatureInfo, TemperatureMonitor},
};

use super::theme;

const HISTORY_LIMIT: usize = 60;

// Navigation pages
#[derive(PartialEq)]
enum Page {
    Overview,
    Performance,
    Processes,
    Storage,
    Network,
    Hardware,
    Battery,
    Temperatures,
    Gpu,
}

// Application state
pub struct MonitorApp {
    sys: System,
    disks: Disks,
    networks: Networks,

    system_info: SystemInfo,
    cpu_info: CpuInfo,
    memory_info: MemoryInfo,
    storage_info: Vec<DiskInfo>,
    network_info: Vec<NetworkInfo>,
    process_info: Vec<ProcessInfo>,
    hardware_info: HardwareInfo,

    battery_monitor: Option<BatteryMonitor>,
    battery_info: Option<BatteryInfo>,

    temperature_monitor: Option<TemperatureMonitor>,
    temperature_info: Vec<TemperatureInfo>,

    gpu_monitor: GpuMonitor,

    cpu_history: VecDeque<f64>,
    memory_history: VecDeque<f64>,

    last_refresh: Instant,
    last_network_refresh: Instant,
    last_storage_refresh: Instant,
    last_process_refresh: Instant,
    last_hardware_refresh: Instant,
    last_battery_refresh: Instant,
    last_temperature_refresh: Instant,
    last_gpu_refresh: Instant,

    current_page: Page,
}

impl MonitorApp {
    // Initialize application
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_theme(&cc.egui_ctx);

        let mut sys = System::new().expect("Failed to initialize system");

        let disks = Disks::new_with_refreshed_list().expect("Failed to retrieve disks");

        let networks = Networks::new_with_refreshed_list().expect("Failed to retrieve networks");

        // Initial resource collection
        sys.refresh_cpu_usage();
        sys.refresh_cpu_frequency();
        sys.refresh_memory();

        refresh_processes(&mut sys);

        // Initialize battery monitoring
        let battery_monitor = BatteryMonitor::new();

        let battery_info = battery_monitor.as_ref().map(|monitor| monitor.get_info());

        // Initialize temperature monitoring
        let temperature_monitor = TemperatureMonitor::new();

        let temperature_info = temperature_monitor
            .as_ref()
            .map(|monitor| monitor.get_info())
            .unwrap_or_default();

        // Initialize GPU monitoring
        let gpu_monitor = GpuMonitor::new();

        Self {
            system_info: get_system_info(),
            cpu_info: get_cpu_info(&sys),
            memory_info: get_memory_info(&sys),
            storage_info: get_storage_info(&disks),
            network_info: Vec::new(),
            process_info: get_process_info(&sys),
            hardware_info: get_hardware_info(&sys),

            battery_monitor,
            battery_info,

            temperature_monitor,
            temperature_info,

            gpu_monitor,

            sys,
            disks,
            networks,

            cpu_history: VecDeque::with_capacity(HISTORY_LIMIT),

            memory_history: VecDeque::with_capacity(HISTORY_LIMIT),

            last_refresh: Instant::now(),
            last_network_refresh: Instant::now(),
            last_storage_refresh: Instant::now(),
            last_process_refresh: Instant::now(),
            last_hardware_refresh: Instant::now(),
            last_battery_refresh: Instant::now(),
            last_temperature_refresh: Instant::now(),
            last_gpu_refresh: Instant::now(),

            current_page: Page::Overview,
        }
    }

    // Refresh system resources
    fn refresh(&mut self) {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        // Refresh CPU frequency
        if self.last_hardware_refresh.elapsed() >= Duration::from_secs(HARDWARE_REFRESH_INTERVAL) {
            self.sys.refresh_cpu_frequency();

            self.last_hardware_refresh = Instant::now();
        }

        self.cpu_info = get_cpu_info(&self.sys);
        self.memory_info = get_memory_info(&self.sys);

        // Refresh network information
        self.networks.refresh(true);

        let elapsed = self
            .last_network_refresh
            .elapsed()
            .as_secs_f64()
            .max(f64::EPSILON);

        self.last_network_refresh = Instant::now();

        self.network_info = get_network_info(&self.networks, elapsed);

        // Refresh storage information
        if self.last_storage_refresh.elapsed() >= Duration::from_secs(STORAGE_REFRESH_INTERVAL) {
            self.disks.refresh(true);

            self.storage_info = get_storage_info(&self.disks);

            self.last_storage_refresh = Instant::now();
        }

        // Refresh process information
        if self.last_process_refresh.elapsed() >= Duration::from_secs(PROCESS_REFRESH_INTERVAL) {
            refresh_processes(&mut self.sys);

            self.process_info = get_process_info(&self.sys);

            self.last_process_refresh = Instant::now();
        }

        // Refresh battery information
        if self.last_battery_refresh.elapsed() >= Duration::from_secs(BATTERY_REFRESH_INTERVAL) {
            if let Some(monitor) = &mut self.battery_monitor {
                self.battery_info = monitor.refresh();

                if self.battery_info.is_none() {
                    self.battery_monitor = None;
                }
            } else {
                self.battery_monitor = BatteryMonitor::new();

                self.battery_info = self
                    .battery_monitor
                    .as_ref()
                    .map(|monitor| monitor.get_info());
            }

            self.last_battery_refresh = Instant::now();
        }

        // Refresh temperature information
        if self.last_temperature_refresh.elapsed()
            >= Duration::from_secs(TEMPERATURE_REFRESH_INTERVAL)
        {
            if let Some(monitor) = &mut self.temperature_monitor {
                self.temperature_info = monitor.refresh();
            }

            self.last_temperature_refresh = Instant::now();
        }

        // Refresh GPU information
        if self.last_gpu_refresh.elapsed() >= Duration::from_secs(GPU_REFRESH_INTERVAL) {
            self.gpu_monitor.refresh();

            self.last_gpu_refresh = Instant::now();
        }

        // Limit CPU history
        if self.cpu_history.len() >= HISTORY_LIMIT {
            self.cpu_history.pop_front();
        }

        // Limit memory history
        if self.memory_history.len() >= HISTORY_LIMIT {
            self.memory_history.pop_front();
        }

        // Store latest readings
        self.cpu_history.push_back(self.cpu_info.usage as f64);

        self.memory_history
            .push_back(self.memory_info.usage_percentage);
    }

    // Overview page
    fn overview_page(&self, ui: &mut egui::Ui) {
        ui.heading("System Overview");
        ui.add_space(10.0);

        ui.label(format!(
            "{} {}",
            self.system_info.os_name, self.system_info.os_version
        ));

        ui.label(format!("Host: {}", self.system_info.host_name));

        ui.label(format!("Kernel: {}", self.system_info.kernel_version));

        ui.label(format!("Uptime: {}", get_uptime()));

        ui.add_space(15.0);

        // CPU summary
        ui.group(|ui| {
            ui.heading("CPU");

            ui.label(&self.hardware_info.cpu_brand);

            ui.label(format!(
                "{} logical processors",
                self.cpu_info.logical_cores
            ));

            ui.add(
                egui::ProgressBar::new(self.cpu_info.usage / 100.0)
                    .show_percentage()
                    .fill(egui::Color32::from_rgb(96, 165, 250)),
            );

            if self.cpu_info.average_frequency > 0 {
                ui.label(format!(
                    "Reported Frequency: {:.2} GHz",
                    self.cpu_info.average_frequency as f64 / 1000.0
                ));
            } else {
                ui.label("Reported Frequency: Unavailable");
            }
        });

        ui.add_space(10.0);

        // Memory summary
        ui.group(|ui| {
            ui.heading("Memory");

            ui.label(format!(
                "{:.2} / {:.2} GiB",
                self.memory_info.used, self.memory_info.total
            ));

            ui.add(
                egui::ProgressBar::new((self.memory_info.usage_percentage / 100.0) as f32)
                    .show_percentage()
                    .fill(egui::Color32::from_rgb(167, 139, 250)),
            );

            ui.label(format!("Available: {:.2} GiB", self.memory_info.available));

            ui.label(format!(
                "Swap: {:.2} / {:.2} GiB",
                self.memory_info.used_swap, self.memory_info.total_swap
            ));
        });

        ui.add_space(10.0);

        // GPU summary
        for (index, gpu) in self.gpu_monitor.get_info().iter().enumerate() {
            ui.group(|ui| {
                ui.heading(format!("GPU {}", index));

                ui.label(&gpu.name);

                match gpu.utilization {
                    Some(usage) => {
                        ui.add(
                            egui::ProgressBar::new((usage / 100.0) as f32)
                                .show_percentage()
                                .fill(egui::Color32::from_rgb(52, 211, 153)),
                        );
                    }

                    None => {
                        ui.label("GPU utilization unavailable");
                    }
                }

                match gpu.shared_usage {
                    Some(usage) => {
                        ui.label(format!("Shared Memory: {}", format_gpu_memory(usage)));
                    }

                    None => {
                        ui.label("Shared Memory: Unavailable");
                    }
                }
            });

            ui.add_space(10.0);
        }

        // Battery summary
        if let Some(battery) = &self.battery_info {
            ui.group(|ui| {
                ui.heading("Battery");

                if battery.percentage.is_finite() && (0.0..=100.0).contains(&battery.percentage) {
                    ui.add(
                        egui::ProgressBar::new(battery.percentage / 100.0)
                            .show_percentage()
                            .fill(battery_color(battery.percentage)),
                    );
                } else {
                    ui.label("Charge level unavailable");
                }

                ui.label(format!("Status: {}", battery.state));

                if let Some(health) = battery.health.filter(|h| h.is_finite()) {
                    ui.label(format!("Battery Health: {:.2}%", health));
                }
            });

            ui.add_space(10.0);
        }

        self.storage_page(ui);
    }

    // Performance page
    fn performance_page(&self, ui: &mut egui::Ui) {
        ui.heading("Performance");
        ui.add_space(10.0);

        ui.label(format!("CPU Usage: {:.2}%", self.cpu_info.usage));

        draw_graph(
            ui,
            "cpu_graph",
            "CPU Usage",
            &self.cpu_history,
            egui::Color32::from_rgb(96, 165, 250),
            REFRESH_INTERVAL,
        );

        ui.add_space(15.0);

        ui.label(format!(
            "Memory Usage: {:.2}%",
            self.memory_info.usage_percentage
        ));

        draw_graph(
            ui,
            "memory_graph",
            "Memory Usage",
            &self.memory_history,
            egui::Color32::from_rgb(167, 139, 250),
            REFRESH_INTERVAL,
        );

        // GPU performance graphs
        for (index, gpu) in self.gpu_monitor.get_info().iter().enumerate() {
            ui.add_space(15.0);

            ui.heading(format!("GPU {} - {}", index, gpu.name));

            match gpu.utilization {
                Some(usage) => {
                    ui.label(format!("GPU Usage: {:.2}%", usage));

                    draw_graph(
                        ui,
                        &format!("performance_gpu_{}", index),
                        "GPU Usage",
                        &gpu.history,
                        egui::Color32::from_rgb(52, 211, 153),
                        GPU_REFRESH_INTERVAL,
                    );
                }

                None => {
                    ui.label("GPU utilization unavailable");
                }
            }
        }
    }

    // Processes page
    fn processes_page(&self, ui: &mut egui::Ui) {
        ui.heading("Top Processes by RAM");
        ui.add_space(10.0);

        egui::Grid::new("process_table")
            .striped(true)
            .spacing([20.0, 10.0])
            .show(ui, |ui| {
                ui.strong("PID");
                ui.strong("Process");
                ui.strong("CPU (%)");
                ui.strong("RAM (MiB)");

                ui.end_row();

                for process in &self.process_info {
                    let cores = self.cpu_info.logical_cores.max(1) as f32;

                    ui.label(process.pid.to_string());
                    ui.label(&process.name);

                    ui.label(format!("{:.2}", process.cpu_usage / cores));

                    ui.label(format!("{:.2}", process.memory_usage));

                    ui.end_row();
                }
            });
    }

    // Storage page
    fn storage_page(&self, ui: &mut egui::Ui) {
        ui.heading("Storage");
        ui.add_space(10.0);

        for disk in &self.storage_info {
            ui.group(|ui| {
                ui.strong(&disk.name);

                ui.label(format!("{:.2} / {:.2} GiB used", disk.used, disk.total));

                ui.add(
                    egui::ProgressBar::new((disk.usage_percentage / 100.0) as f32)
                        .show_percentage(),
                );

                ui.label(format!("Available: {:.2} GiB", disk.available));
            });

            ui.add_space(10.0);
        }
    }

    // Network page
    fn network_page(&self, ui: &mut egui::Ui) {
        ui.heading("Network");
        ui.add_space(10.0);

        if self.network_info.is_empty() {
            ui.label("Collecting network information...");
        }

        for network in &self.network_info {
            ui.group(|ui| {
                ui.strong(&network.interface);

                ui.label(format!("Download: {:.2} KiB/s", network.download_speed));

                ui.label(format!("Upload: {:.2} KiB/s", network.upload_speed));
            });

            ui.add_space(10.0);
        }
    }

    // Hardware information page
    fn hardware_page(&self, ui: &mut egui::Ui) {
        ui.heading("Hardware Information");
        ui.add_space(10.0);

        // Processor specifications
        ui.group(|ui| {
            ui.heading("Processor");

            ui.label(format!("Model: {}", self.hardware_info.cpu_brand));

            ui.label(format!("Manufacturer: {}", self.hardware_info.cpu_vendor));

            let physical_cores = self
                .hardware_info
                .physical_cores
                .map(|count| count.to_string())
                .unwrap_or_else(|| "Unavailable".to_string());

            ui.label(format!("Physical Cores: {}", physical_cores));

            ui.label(format!(
                "Logical Processors: {}",
                self.hardware_info.logical_cores
            ));

            if self.cpu_info.average_frequency > 0 {
                ui.label(format!(
                    "Average Reported Frequency: {:.2} GHz",
                    self.cpu_info.average_frequency as f64 / 1000.0
                ));
            } else {
                ui.label("Reported Frequency: Unavailable");
            }

            ui.label(format!("Architecture: {}", self.hardware_info.architecture));
        });

        ui.add_space(15.0);

        // System specifications
        ui.group(|ui| {
            ui.heading("System");

            ui.label(format!(
                "Operating System: {} {}",
                self.system_info.os_name, self.system_info.os_version
            ));

            ui.label(format!(
                "Kernel Version: {}",
                self.system_info.kernel_version
            ));

            ui.label(format!("System Uptime: {}", get_uptime()));

            ui.label(format!("Usable RAM: {:.2} GiB", self.memory_info.total));
        });

        ui.add_space(15.0);

        // Graphics adapter specifications
        ui.group(|ui| {
            ui.heading("Graphics Adapters");

            let adapters = self.gpu_monitor.get_info();

            if adapters.is_empty() {
                ui.label("No supported graphics adapters detected");
            }

            for (index, gpu) in adapters.iter().enumerate() {
                ui.label(format!("GPU {}: {}", index, gpu.name));

                ui.label(format!("Manufacturer: {}", gpu.manufacturer));

                ui.label(format!(
                    "Dedicated Memory: {}",
                    format_gpu_memory(gpu.dedicated_memory)
                ));

                ui.label(format!(
                    "Shared Memory Capacity: {}",
                    format_gpu_memory(gpu.shared_memory)
                ));

                ui.separator();
            }
        });

        ui.add_space(15.0);

        // Logical processor utilization
        ui.heading("Logical Processor Utilization");
        ui.add_space(10.0);

        egui::Grid::new("logical_processors")
            .num_columns(2)
            .spacing([20.0, 10.0])
            .show(ui, |ui| {
                for (index, core) in self.cpu_info.cores.iter().enumerate() {
                    ui.group(|ui| {
                        ui.vertical(|ui| {
                            ui.set_min_width(200.0);

                            ui.label(format!("CPU {}", core.index));

                            ui.add(
                                egui::ProgressBar::new(core.usage / 100.0)
                                    .show_percentage()
                                    .desired_width(200.0)
                                    .fill(egui::Color32::from_rgb(96, 165, 250)),
                            );

                            if core.frequency > 0 {
                                ui.small(format!(
                                    "{:.2} GHz (reported)",
                                    core.frequency as f64 / 1000.0
                                ));
                            } else {
                                ui.small("Frequency unavailable");
                            }
                        });
                    });

                    if (index + 1) % 2 == 0 {
                        ui.end_row();
                    }
                }

                if self.cpu_info.cores.len() % 2 != 0 {
                    ui.end_row();
                }
            });
    }

    // Battery page
    fn battery_page(&self, ui: &mut egui::Ui) {
        ui.heading("Battery Information");
        ui.add_space(10.0);

        let Some(battery) = &self.battery_info else {
            ui.group(|ui| {
                ui.heading("Battery Unavailable");

                ui.label("No supported battery information was detected.");

                ui.label("Battery detection will be retried automatically.");
            });

            return;
        };

        // Battery charge level
        ui.group(|ui| {
            ui.heading("Battery Level");

            if battery.percentage.is_finite() && (0.0..=100.0).contains(&battery.percentage) {
                ui.add(
                    egui::ProgressBar::new(battery.percentage / 100.0)
                        .show_percentage()
                        .fill(battery_color(battery.percentage)),
                );
            } else {
                ui.label("Charge level unavailable");
            }

            ui.label(format!("Status: {}", battery.state));

            let remaining = battery.time_remaining.as_deref().unwrap_or("Unavailable");

            let time_label = if battery.state == "Charging" {
                "Estimated time until full"
            } else if battery.state == "Discharging" {
                "Estimated remaining battery time"
            } else {
                "Estimated battery time"
            };

            ui.label(format!("{}: {}", time_label, remaining));
        });

        ui.add_space(15.0);

        // Battery health
        ui.group(|ui| {
            ui.heading("Battery Health");

            match battery.health.filter(|h| h.is_finite()) {
                Some(health) => {
                    let color = if health >= 80.0 {
                        egui::Color32::from_rgb(34, 197, 94)
                    } else if health >= 60.0 {
                        egui::Color32::from_rgb(234, 179, 8)
                    } else {
                        egui::Color32::from_rgb(239, 68, 68)
                    };

                    ui.add(
                        egui::ProgressBar::new((health / 100.0).clamp(0.0, 1.0))
                            .text(format!("{:.2}%", health))
                            .fill(color),
                    );

                    ui.label(format!(
                        "Estimated Capacity Wear: {:.2}%",
                        (100.0 - health).max(0.0)
                    ));
                }

                None => {
                    ui.label("Battery health unavailable");
                }
            }
        });

        ui.add_space(15.0);

        // Battery specifications
        ui.group(|ui| {
            ui.heading("Battery Specifications");

            if battery.design_capacity.is_finite() && battery.design_capacity > 0.0 {
                ui.label(format!(
                    "Design Capacity: {:.2} Wh",
                    battery.design_capacity
                ));
            } else {
                ui.label("Design Capacity: Unavailable");
            }

            if battery.full_capacity.is_finite() && battery.full_capacity > 0.0 {
                ui.label(format!(
                    "Full Charge Capacity: {:.2} Wh",
                    battery.full_capacity
                ));
            } else {
                ui.label("Full Charge Capacity: Unavailable");
            }

            if battery.current_energy.is_finite() && battery.current_energy >= 0.0 {
                ui.label(format!("Current Energy: {:.2} Wh", battery.current_energy));
            } else {
                ui.label("Current Energy: Unavailable");
            }

            if battery.voltage.is_finite() && battery.voltage > 0.0 {
                ui.label(format!("Voltage: {:.2} V", battery.voltage));
            } else {
                ui.label("Voltage: Unavailable");
            }

            if battery.power_rate.is_finite() {
                ui.label(format!("Reported Power Rate: {:.2} W", battery.power_rate));
            } else {
                ui.label("Power Rate: Unavailable");
            }

            match battery.cycle_count {
                Some(cycles) => {
                    ui.label(format!("Cycle Count: {}", cycles));
                }

                None => {
                    ui.label("Cycle Count: Unavailable");
                }
            }
        });

        ui.add_space(10.0);

        ui.small(format!(
            "Battery refresh interval: {} seconds",
            BATTERY_REFRESH_INTERVAL
        ));
    }

    // Hardware temperatures page
    fn temperature_page(&self, ui: &mut egui::Ui) {
        ui.heading("Hardware Temperatures");
        ui.add_space(10.0);

        if self.temperature_info.is_empty() {
            ui.group(|ui| {
                ui.heading("No Temperature Sensors");

                ui.label("No supported temperature sensors were detected.");

                ui.label(
                    "Windows may not expose all hardware \
                    temperature sensors.",
                );

                ui.label(
                    "Some hardware requires additional \
                    sensor drivers.",
                );
            });

            return;
        }

        for sensor in &self.temperature_info {
            ui.group(|ui| {
                ui.heading(&sensor.label);

                match sensor.temperature.filter(|t| t.is_finite()) {
                    Some(temperature) => {
                        let critical = sensor.critical.filter(|t| t.is_finite() && *t > 0.0);

                        let is_critical = critical.is_some_and(|limit| temperature >= limit);

                        let color = if is_critical {
                            egui::Color32::from_rgb(239, 68, 68)
                        } else {
                            egui::Color32::from_rgb(96, 165, 250)
                        };

                        ui.colored_label(
                            color,
                            egui::RichText::new(format!("{:.1} °C", temperature)).size(28.0),
                        );

                        if is_critical {
                            ui.colored_label(color, "Reported critical threshold reached");
                        }
                    }

                    None => {
                        ui.label("Temperature unavailable");
                    }
                }

                match sensor.critical.filter(|t| t.is_finite()) {
                    Some(critical) if critical > 0.0 => {
                        ui.label(format!("Critical Threshold: {:.1} °C", critical));
                    }

                    _ => {
                        ui.label("Critical Threshold: Unavailable");
                    }
                }
            });

            ui.add_space(10.0);
        }

        ui.small(format!(
            "Temperature refresh interval: {} seconds",
            TEMPERATURE_REFRESH_INTERVAL
        ));
    }

    // GPU monitoring page
    fn gpu_page(&self, ui: &mut egui::Ui) {
        ui.heading("Graphics Processing Units");
        ui.add_space(10.0);

        let adapters = self.gpu_monitor.get_info();

        // Handle unavailable graphics adapters
        if adapters.is_empty() {
            ui.group(|ui| {
                ui.heading("No GPU Detected");

                ui.label("No supported graphics adapters were detected.");

                ui.label(
                    "Check your graphics drivers and Windows \
                    graphics adapter settings.",
                );
            });

            return;
        }

        ui.label(format!("{} graphics adapter(s) detected", adapters.len()));

        ui.add_space(10.0);

        // Display each detected GPU
        for (index, gpu) in adapters.iter().enumerate() {
            ui.push_id(index, |ui| {
                // GPU specifications
                ui.group(|ui| {
                    ui.heading(format!("GPU {} - {}", index, gpu.name));

                    ui.label(format!("Manufacturer: {}", gpu.manufacturer));

                    ui.label(format!(
                        "Dedicated Memory Capacity: {}",
                        format_gpu_memory(gpu.dedicated_memory)
                    ));

                    ui.label(format!(
                        "Shared Memory Capacity: {}",
                        format_gpu_memory(gpu.shared_memory)
                    ));
                });

                ui.add_space(10.0);

                // GPU utilization
                ui.group(|ui| {
                    ui.heading("GPU Utilization");

                    match gpu.utilization {
                        Some(usage) => {
                            ui.colored_label(
                                egui::Color32::from_rgb(52, 211, 153),
                                egui::RichText::new(format!("{:.2}%", usage)).size(28.0),
                            );

                            ui.add(
                                egui::ProgressBar::new((usage / 100.0) as f32)
                                    .show_percentage()
                                    .fill(egui::Color32::from_rgb(52, 211, 153)),
                            );

                            ui.add_space(10.0);

                            draw_graph(
                                ui,
                                &format!("gpu_graph_{}", index),
                                "GPU Usage",
                                &gpu.history,
                                egui::Color32::from_rgb(52, 211, 153),
                                GPU_REFRESH_INTERVAL,
                            );
                        }

                        None => {
                            ui.label("GPU utilization unavailable");

                            ui.small(
                                "Waiting for valid Windows \
                                performance counter readings.",
                            );
                        }
                    }
                });

                ui.add_space(10.0);

                // Dedicated GPU memory
                gpu_memory_card(
                    ui,
                    "Dedicated GPU Memory",
                    gpu.dedicated_usage,
                    gpu.dedicated_memory,
                    egui::Color32::from_rgb(167, 139, 250),
                );

                ui.add_space(10.0);

                // Shared GPU memory
                gpu_memory_card(
                    ui,
                    "Shared GPU Memory",
                    gpu.shared_usage,
                    gpu.shared_memory,
                    egui::Color32::from_rgb(96, 165, 250),
                );

                ui.add_space(10.0);

                // Additional information
                ui.group(|ui| {
                    ui.heading("Additional Information");

                    ui.label("GPU Temperature: Not implemented");
                    ui.label("GPU Clock Speed: Not implemented");

                    ui.small(
                        "Additional hardware sensors will be \
                        introduced in a later phase.",
                    );
                });

                ui.add_space(15.0);
                ui.separator();
                ui.add_space(15.0);
            });
        }

        ui.small(format!(
            "GPU refresh interval: {} seconds",
            GPU_REFRESH_INTERVAL
        ));

        ui.small("Utilization represents the busiest detected GPU engine.");
    }
}

// Reusable GPU memory card
fn gpu_memory_card(
    ui: &mut egui::Ui,
    title: &str,
    usage: Option<u64>,
    capacity: u64,
    color: egui::Color32,
) {
    ui.group(|ui| {
        ui.heading(title);

        ui.label(format!(
            "Reported Capacity: {}",
            format_gpu_memory(capacity)
        ));

        match usage {
            Some(used) => {
                ui.label(format!("Current Usage: {}", format_gpu_memory(used)));

                if capacity > 0 {
                    let percentage = used as f64 / capacity as f64 * 100.0;

                    ui.add(
                        egui::ProgressBar::new((percentage / 100.0).clamp(0.0, 1.0) as f32)
                            .text(format!("{:.2}%", percentage))
                            .fill(color),
                    );
                } else {
                    ui.small(
                        "Percentage unavailable because the \
                        reported capacity is zero.",
                    );
                }
            }

            None => {
                ui.label("Current Usage: Unavailable");
            }
        }
    });
}

// Battery charge indicator colour
fn battery_color(percentage: f32) -> egui::Color32 {
    if percentage <= 20.0 {
        egui::Color32::from_rgb(239, 68, 68)
    } else if percentage <= 40.0 {
        egui::Color32::from_rgb(234, 179, 8)
    } else {
        egui::Color32::from_rgb(34, 197, 94)
    }
}

// Reusable performance graph
fn draw_graph(
    ui: &mut egui::Ui,
    id: &str,
    name: &str,
    history: &VecDeque<f64>,
    color: egui::Color32,
    sample_interval: u64,
) {
    if history.is_empty() {
        ui.label("Collecting performance data...");
        return;
    }

    let points: Vec<[f64; 2]> = history
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let age = (history.len() - 1 - index) as f64 * sample_interval as f64;

            [-age, *value]
        })
        .collect();

    let history_duration = (HISTORY_LIMIT - 1) as f64 * sample_interval as f64;

    Plot::new(id)
        .height(180.0)
        .include_x(-history_duration)
        .include_x(0.0)
        .include_y(0.0)
        .include_y(100.0)
        .allow_zoom(false)
        .allow_drag(false)
        .show(ui, |plot_ui| {
            plot_ui.line(Line::new(name, points).color(color).width(2.0));
        });

    ui.small("Horizontal axis: approximate seconds before latest sample");
}

// Main GUI implementation
impl eframe::App for MonitorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let interval = Duration::from_secs(REFRESH_INTERVAL);

        // Refresh resource information
        if self.last_refresh.elapsed() >= interval {
            self.refresh();
            self.last_refresh = Instant::now();
        }

        // Schedule the next GUI update
        ui.ctx()
            .request_repaint_after(interval.saturating_sub(self.last_refresh.elapsed()));

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("System Monitor");
            ui.separator();

            // Navigation menu
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.current_page, Page::Overview, "Overview");

                ui.selectable_value(&mut self.current_page, Page::Performance, "Performance");

                ui.selectable_value(&mut self.current_page, Page::Processes, "Processes");

                ui.selectable_value(&mut self.current_page, Page::Storage, "Storage");

                ui.selectable_value(&mut self.current_page, Page::Network, "Network");

                ui.selectable_value(&mut self.current_page, Page::Hardware, "Hardware");

                ui.selectable_value(&mut self.current_page, Page::Battery, "Battery");

                ui.selectable_value(&mut self.current_page, Page::Temperatures, "Temperatures");

                ui.selectable_value(&mut self.current_page, Page::Gpu, "GPU");
            });

            ui.separator();
            ui.add_space(10.0);

            // Display selected page
            egui::ScrollArea::vertical().show(ui, |ui| match self.current_page {
                Page::Overview => self.overview_page(ui),

                Page::Performance => self.performance_page(ui),

                Page::Processes => self.processes_page(ui),

                Page::Storage => self.storage_page(ui),

                Page::Network => self.network_page(ui),

                Page::Hardware => self.hardware_page(ui),

                Page::Battery => self.battery_page(ui),

                Page::Temperatures => self.temperature_page(ui),

                Page::Gpu => self.gpu_page(ui),
            });
        });
    }
}
