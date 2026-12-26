mod end_task;
use end_task::Target;
use super::{MIB, Row};
use eframe::egui::{self, Color32, Ui};
use egui_plot::{Line, Plot};
use std::{collections::VecDeque, time::Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const LIMIT: usize = 60;

struct Sample {
    at: Instant,
    cpu: f64,
    ram: f64,
}

pub(super) struct Details {
    pid: u32,
    start: u64,
    name: String,
    path: Option<String>,
    runtime: u64,
    samples: VecDeque<Sample>,
    stopped: bool,
    target: Result<Target, String>,
    confirm: Option<Instant>,
    result: Option<String>,
}

impl Details {
    fn new(row: &Row) -> Self {
        Self {
            pid: row.pid,
            start: row.start,
            name: row.name.clone(),
            path: None,
            runtime: row.runtime,
            samples: VecDeque::with_capacity(LIMIT),
            stopped: false,
            target: Err("No verified process.".into()),
            confirm: None,
            result: None,
        }
    }

    pub(super) fn open(row: &Row, at: Instant, sys: &System) -> Self {
        let mut view = Self::new(row);
        view.observe(Some(row), at);
        if row.start != 0 {
            view.path = view.lookup(sys).or_else(|| {
                // The regular lightweight refresh may omit executable paths.
                let mut probe = System::new().ok()?;
                let pid = Pid::from_u32(row.pid);
                probe.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[pid]),
                    true,
                    ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
                );
                view.lookup(&probe)
            });
        }
        view.target = Target::capture(row.pid, row.start, &row.name, view.path.as_deref());
        view
    }

    fn lookup(&self, sys: &System) -> Option<String> {
        let p = sys.process(Pid::from_u32(self.pid))?;
        if p.start_time() != self.start || p.name().to_string_lossy().as_ref() != self.name.as_str() {
            return None;
        }
        let path = p.exe()?;
        if !path.is_absolute() {
            return None;
        }
        Some(path.to_string_lossy().into_owned())
    }

    pub(super) fn update(&mut self, rows: &[Row], at: Instant) {
        self.observe(rows.iter().find(|r| r.pid == self.pid), at);
    }

    fn observe(&mut self, row: Option<&Row>, at: Instant) {
        if self.stopped {
            return;
        }
        let Some(row) = row.filter(|r| {
            r.pid == self.pid && r.start == self.start && r.name == self.name
        }) else {
            self.stopped = true;
            self.target = Err("Process unavailable.".into());
            self.confirm = None;
            return;
        };
        if self.samples.back().is_some_and(|s| at <= s.at) {
            return;
        }
        if self.samples.len() == LIMIT {
            self.samples.pop_front();
        }
        self.runtime = row.runtime;
        self.samples.push_back(Sample {
            at,
            cpu: f64::from(row.cpu),
            ram: row.bytes as f64 / MIB,
        });
    }

    fn actions(&mut self, ui: &mut Ui, paused: bool) {
        if paused || self.stopped {
            self.confirm = None;
        }
        if self.stopped {
            return;
        }
        if let Some(message) = &self.result {
            ui.label(message);
            return;
        }
        let target = match &self.target {
            Ok(target) => target,
            Err(reason) => {
                ui.colored_label(Color32::GOLD, format!("End Task unavailable. {reason}"));
                return;
            }
        };
        if paused {
            return;
        }
        if let Some(when) = self.confirm {
            if when.elapsed().as_secs() >= 15 || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.confirm = None;
                return;
            }
            ui.group(|ui| {
                ui.strong(format!("Force end {} (PID {})?", self.name, self.pid));
                ui.colored_label(Color32::GOLD, "Unsaved work may be lost. This ends only the selected process.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.confirm = None;
                    } else if ui.button("Force end this process").clicked() {
                        self.confirm = None;
                        self.result = Some(match target.end() {
                            Ok(()) => "Termination requested. Waiting for the next refresh.".to_owned(),
                            Err(reason) => reason,
                        });
                    }
                });
            });
        } else if ui.button("End Task...").clicked() {
            self.confirm = Some(Instant::now());
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, paused: bool) -> bool {
        let back = ui.button("< Back to processes").clicked();
        egui::ScrollArea::vertical().id_salt(("details", self.pid, self.start)).show(ui, |ui| {
            ui.heading(&self.name);
            ui.label(format!("PID {}   |   {} of {LIMIT} samples", self.pid, self.samples.len()));
            if self.stopped {
                ui.colored_label(Color32::GOLD, "Process exited or changed. Showing last recorded values.");
            }
            if self.start == 0 {
                ui.small("Start time unavailable. Tracking by PID and name only.");
            } else {
                let t = self.runtime;
                ui.label(format!("Runtime  {} h {:02} min {:02} s", t / 3600, t / 60 % 60, t % 60));
            }
            ui.label(format!("Executable  {}", self.path.as_deref().unwrap_or("Unavailable")));
            if !back {
                self.actions(ui, paused);
            }
            ui.separator();
            if let Some(last) = self.samples.back() {
                ui.heading(format!("CPU  {:.2}%", last.cpu));
                self.plot(ui, "CPU %", last.at, Color32::from_rgb(94, 170, 255), |s| s.cpu);
                ui.heading(format!("Working set  {:.2} MiB", last.ram));
                self.plot(ui, "RAM MiB", last.at, Color32::from_rgb(85, 210, 171), |s| s.ram);
                ui.small("Seconds relative to the latest sample. Gaps between observations are connected.");
            }
        });
        back
    }

    fn plot(&self, ui: &mut Ui, label: &str, end: Instant, color: Color32, value: fn(&Sample) -> f64) {
        if self.samples.len() < 2 {
            if !self.stopped {
                ui.small("Waiting for the next process refresh...");
            }
            return;
        }
        let points: Vec<[f64; 2]> = self.samples.iter()
            .map(|s| [-end.duration_since(s.at).as_secs_f64(), value(s)])
            .collect();
        Plot::new((label, self.pid, self.start))
            .height(145.0).allow_drag(false).allow_zoom(false)
            .include_y(0.0).include_y(1.0)
            .show(ui, |plot| plot.line(Line::new(label, points).color(color).width(2.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn worker() -> Row {
        let mut row = Row::new(7, "worker".into(), 5.0, 2 * 1024 * 1024);
        row.start = 123;
        row
    }

    #[test]
    fn one_sample_per_refresh() {
        let r = worker();
        let mut d = Details::new(&r);
        let now = Instant::now();
        d.observe(Some(&r), now);
        d.observe(Some(&r), now);
        assert_eq!(d.samples.len(), 1);
        assert_eq!(d.samples[0].ram, 2.0);
    }

    #[test]
    fn history_keeps_latest_sixty() {
        let mut r = worker();
        let mut d = Details::new(&r);
        let now = Instant::now();
        for n in 0..65 {
            r.cpu = n as f32;
            d.observe(Some(&r), now + Duration::from_secs(n));
        }
        assert_eq!(d.samples.len(), LIMIT);
        assert_eq!(d.samples[0].cpu, 5.0);
    }

    #[test]
    fn reused_pid_stops_history() {
        let mut r = worker();
        let mut d = Details::new(&r);
        r.start += 1;
        d.update(&[r], Instant::now());
        assert!(d.stopped && d.samples.is_empty());
    }

    #[test]
    fn exit_freezes_last_sample() {
        let r = worker();
        let mut d = Details::new(&r);
        let now = Instant::now();
        d.observe(Some(&r), now);
        d.update(&[], now);
        d.update(&[r], now + Duration::from_secs(3));
        assert!(d.stopped);
        assert_eq!(d.samples.len(), 1);
    }
}
