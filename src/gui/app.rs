use std::collections::VecDeque;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_plot::{Line, Plot};

use sysinfo::{Disks, Networks, System};

use crate::config::{PROCESS_REFRESH_INTERVAL, REFRESH_INTERVAL, STORAGE_REFRESH_INTERVAL};

use crate::monitors::{
    cpu::{CpuInfo, get_cpu_info},
    memory::{MemoryInfo, get_memory_info},
    network::{NetworkInfo, get_network_info},
    process::{ProcessInfo, get_process_info, refresh_processes},
    storage::{DiskInfo, get_storage_info},
    system::{SystemInfo, get_system_info},
};

use super::theme;

const HISTORY_LIMIT: usize = 60;

#[derive(PartialEq)]
enum Page {
    Overview,
    Performance,
    Processes,
    Storage,
    Network,
}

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

    cpu_history: VecDeque<f64>,
    memory_history: VecDeque<f64>,

    last_refresh: Instant,
    last_network_refresh: Instant,
    last_storage_refresh: Instant,
    last_process_refresh: Instant,

    current_page: Page,
}

impl MonitorApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_theme(&cc.egui_ctx);

        let mut sys = System::new().expect("Failed to initialize system");

        let disks = Disks::new_with_refreshed_list().expect("Failed to retrieve disks");

        let networks = Networks::new_with_refreshed_list().expect("Failed to retrieve networks");

        sys.refresh_cpu_usage();
        sys.refresh_memory();
        refresh_processes(&mut sys);

        Self {
            system_info: get_system_info(),
            cpu_info: get_cpu_info(&sys),
            memory_info: get_memory_info(&sys),
            storage_info: get_storage_info(&disks),
            network_info: Vec::new(),
            process_info: get_process_info(&sys),

            sys,
            disks,
            networks,

            cpu_history: VecDeque::with_capacity(HISTORY_LIMIT),
            memory_history: VecDeque::with_capacity(HISTORY_LIMIT),

            last_refresh: Instant::now(),
            last_network_refresh: Instant::now(),
            last_storage_refresh: Instant::now(),
            last_process_refresh: Instant::now(),

            current_page: Page::Overview,
        }
    }

    fn refresh(&mut self) {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        self.cpu_info = get_cpu_info(&self.sys);
        self.memory_info = get_memory_info(&self.sys);

        self.networks.refresh(true);

        let elapsed = self.last_network_refresh.elapsed().as_secs_f64();

        self.last_network_refresh = Instant::now();

        self.network_info = get_network_info(&self.networks, elapsed);

        if self.last_storage_refresh.elapsed() >= Duration::from_secs(STORAGE_REFRESH_INTERVAL) {
            self.disks.refresh(true);

            self.storage_info = get_storage_info(&self.disks);

            self.last_storage_refresh = Instant::now();
        }

        if self.last_process_refresh.elapsed() >= Duration::from_secs(PROCESS_REFRESH_INTERVAL) {
            refresh_processes(&mut self.sys);

            self.process_info = get_process_info(&self.sys);

            self.last_process_refresh = Instant::now();
        }

        // Keep only the most recent 60 samples.
        if self.cpu_history.len() >= HISTORY_LIMIT {
            self.cpu_history.pop_front();
        }

        if self.memory_history.len() >= HISTORY_LIMIT {
            self.memory_history.pop_front();
        }

        self.cpu_history.push_back(self.cpu_info.usage as f64);

        self.memory_history
            .push_back(self.memory_info.usage_percentage);
    }

    fn overview_page(&self, ui: &mut egui::Ui) {
        ui.heading("System Overview");
        ui.add_space(10.0);

        ui.label(format!(
            "{} {}",
            self.system_info.os_name, self.system_info.os_version
        ));

        ui.label(format!("Host: {}", self.system_info.host_name));

        ui.label(format!("Kernel: {}", self.system_info.kernel_version));

        ui.add_space(15.0);

        ui.group(|ui| {
            ui.heading("CPU");

            ui.label(format!(
                "{} logical processors",
                self.cpu_info.logical_cores
            ));

            ui.add(
                egui::ProgressBar::new(self.cpu_info.usage / 100.0)
                    .show_percentage()
                    .fill(egui::Color32::from_rgb(96, 165, 250)),
            );
        });

        ui.add_space(10.0);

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

        self.storage_page(ui);
    }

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
        );
    }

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

    fn network_page(&self, ui: &mut egui::Ui) {
        ui.heading("Network");
        ui.add_space(10.0);

        for network in &self.network_info {
            ui.group(|ui| {
                ui.strong(&network.interface);

                ui.label(format!("Download: {:.2} KiB/s", network.download_speed));

                ui.label(format!("Upload: {:.2} KiB/s", network.upload_speed));
            });

            ui.add_space(10.0);
        }
    }
}

fn draw_graph(
    ui: &mut egui::Ui,
    id: &str,
    name: &str,
    history: &VecDeque<f64>,
    color: egui::Color32,
) {
    let points: Vec<[f64; 2]> = history
        .iter()
        .enumerate()
        .map(|(index, value)| [index as f64, *value])
        .collect();

    Plot::new(id)
        .height(180.0)
        .include_y(0.0)
        .include_y(100.0)
        .allow_zoom(false)
        .allow_drag(false)
        .show(ui, |plot_ui| {
            plot_ui.line(Line::new(name, points).color(color).width(2.0));
        });
}

impl eframe::App for MonitorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let interval = Duration::from_secs(REFRESH_INTERVAL);

        if self.last_refresh.elapsed() >= interval {
            self.refresh();
            self.last_refresh = Instant::now();
        }

        ui.ctx()
            .request_repaint_after(interval.saturating_sub(self.last_refresh.elapsed()));

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("System Monitor");
            ui.separator();

            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.current_page, Page::Overview, "Overview");

                ui.selectable_value(&mut self.current_page, Page::Performance, "Performance");

                ui.selectable_value(&mut self.current_page, Page::Processes, "Processes");

                ui.selectable_value(&mut self.current_page, Page::Storage, "Storage");

                ui.selectable_value(&mut self.current_page, Page::Network, "Network");
            });

            ui.separator();
            ui.add_space(10.0);

            egui::ScrollArea::vertical().show(ui, |ui| match self.current_page {
                Page::Overview => self.overview_page(ui),

                Page::Performance => self.performance_page(ui),

                Page::Processes => self.processes_page(ui),

                Page::Storage => self.storage_page(ui),

                Page::Network => self.network_page(ui),
            });
        });
    }
}
