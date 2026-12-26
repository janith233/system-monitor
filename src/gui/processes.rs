mod details;
use details::Details;
use std::time::Instant;
use crate::config::{MIB, PROCESS_REFRESH_INTERVAL};
use eframe::egui::{self, Ui};
use sysinfo::{Pid, Process, System};

#[derive(Default, Copy, Clone, PartialEq, Eq)]
enum Column {
    Name,
    Pid,
    Cpu,
    #[default]
    Ram,
}

struct Row {
    pid: u32,
    name: String,
    folded: String,
    cpu: f32,
    bytes: u64,
    start: u64,
    runtime: u64,
}

impl Row {
    fn from_process(p: &Process, cores: f32) -> Self {
        let mut row = Self::new(
            p.pid().as_u32(),
            p.name().to_string_lossy().into_owned(),
            p.cpu_usage() / cores,
            p.memory(),
        );
        row.start = p.start_time();
        row.runtime = p.run_time();
        row
    }

    fn new(pid: u32, name: String, cpu: f32, bytes: u64) -> Self {
        Self { pid, folded: name.to_lowercase(), name, cpu, bytes, start: 0, runtime: 0 }
    }
}

#[derive(Default)]
pub(super) struct ProcessTable {
    rows: Vec<Row>,
    visible: Vec<usize>,
    query: String,
    column: Column,
    ascending: bool,
    ready: bool,
    paused: bool,
    details: Option<(u32, Details)>,
    sampled: Option<Instant>,
}

impl ProcessTable {
    pub(super) fn invalidate(&mut self) {
        self.ready = false;
    }

    fn snapshot(&mut self, sys: &System) {
        let cores = sys.cpus().len().max(1) as f32;
        let now = Instant::now();
        self.ready = true;
        // Keep the table snapshot frozen while a single process is being viewed.
        // Details::update still checks name and start time, including PID reuse.
        if let Some((pid, view)) = &mut self.details {
            let selected = sys.process(Pid::from_u32(*pid)).map(|p| Row::from_process(p, cores));
            view.update(selected.as_slice(), now);
            return;
        }
        self.sampled = Some(now);
        self.rows.clear();
        self.rows.extend(sys.processes().values().map(|p| Row::from_process(p, cores)));
        self.rebuild();
    }

    fn leave_details(&mut self) {
        self.details = None;
        // Paused tables retain their original sample until Resume.
        self.ready = false;
    }

    fn sort_by(&mut self, column: Column) {
        self.ascending = if self.column == column {
            !self.ascending
        } else {
            matches!(column, Column::Name | Column::Pid)
        };
        self.column = column;
    }

    fn rebuild(&mut self) {
        let term = self.query.trim().to_lowercase();
        let pid = term.parse::<u32>().ok();
        let rows = &self.rows;
        self.visible.clear();
        self.visible.extend((0..rows.len()).filter(|&i| match pid {
            Some(value) => rows[i].pid == value,
            None => rows[i].folded.contains(&term),
        }));
        self.visible.sort_unstable_by(|&i, &j| {
            let (a,b) = (&rows[i], &rows[j]);
            let order = match self.column {
                Column::Name => a.folded.cmp(&b.folded),
                Column::Pid => a.pid.cmp(&b.pid),
                Column::Cpu => a.cpu.total_cmp(&b.cpu),
                Column::Ram => a.bytes.cmp(&b.bytes),
            };
            let direction = if self.ascending { order } else { order.reverse() };
            direction.then_with(|| a.pid.cmp(&b.pid))
        });
    }

    pub(super) fn show(&mut self, ui: &mut Ui, sys: &System) {
        ui.heading("Processes");
        let mut reset = false;
        ui.horizontal_wrapped(|ui| {
            if self.details.is_none() {
                reset = ui.add(egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Process name or exact PID").desired_width(270.0)).changed();
                if ui.button("Clear").clicked() {
                    self.query.clear();
                    reset = true;
                }
            }
            if ui.button(if self.paused { "Resume" } else { "Pause updates" }).clicked() {
                self.paused = !self.paused;
            }
        });
        if !self.ready && (!self.paused || self.rows.is_empty()) {
            self.snapshot(sys);
        }
        if let Some((_, view)) = &mut self.details {
            if self.paused {
                ui.small("Paused. Resume to refresh readings and check for exit.");
            }
            if view.show(ui, self.paused) {
                self.leave_details();
                ui.ctx().request_repaint();
            }
            return;
        }
        let widths = [(ui.available_width() - 345.0).max(130.0), 80.0, 94.0, 115.0];
        ui.horizontal(|ui| {
            for (i,(col,title)) in [(Column::Name,"Name"),(Column::Pid,"PID"),
                (Column::Cpu,"CPU %"),(Column::Ram,"RAM (MiB)")].into_iter().enumerate() {
                let marker = if col != self.column { "" } else if self.ascending { " ^" } else { " v" };
                if ui.add_sized([widths[i],26.0],egui::Button::new(format!("{title}{marker}"))).clicked() {
                    self.sort_by(col);
                    reset = true;
                }
            }
        });
        if reset {
            self.rebuild();
        }
        let status = if self.paused { "Table paused".to_owned() }
            else { format!("Refresh every {PROCESS_REFRESH_INTERVAL} s") };
        ui.small(format!("{} of {} processes  |  {status}  |  Click a name for details",self.visible.len(),self.rows.len()));
        if self.visible.is_empty() {
            ui.label(if self.rows.is_empty() { "No process data available" } else { "No matching processes" });
            return;
        }
        let mut scroll = egui::ScrollArea::vertical().id_salt("process_table");
        if reset { scroll = scroll.vertical_scroll_offset(0.0); }
        let height = ui.text_style_height(&egui::TextStyle::Body).max(ui.spacing().interact_size.y).max(24.0);
        scroll.show_rows(ui, height, self.visible.len(), |ui, range| {
            for index in range {
                let r = &self.rows[self.visible[index]];
                ui.horizontal(|ui| {
                    let name = egui::Label::new(&r.name).truncate().sense(egui::Sense::click());
                    if ui.add_sized([widths[0], height], name).on_hover_text(&r.name).clicked() {
                        let at = self.sampled.unwrap_or_else(Instant::now);
                        self.details = Some((r.pid, Details::open(r, at, sys)));
                    }
                    for (width, label) in [
                        (widths[1],r.pid.to_string()),
                        (widths[2],format!("{:.2}",r.cpu)),
                        (widths[3],format!("{:.2}",r.bytes as f64 / MIB)),
                    ] {
                        ui.add_sized([width,height],egui::Label::new(label).truncate());
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn table() -> ProcessTable {
        ProcessTable {
            rows: vec![
                Row::new(120,"Zed.exe".into(),3.0,20),
                Row::new(12,"worker.exe".into(),9.0,10),
                Row::new(7,"Browser.exe".into(),1.0,20),
            ],
            ..Default::default()
        }
    }
    fn ids(t: &mut ProcessTable) -> Vec<u32> {
        t.rebuild();
        t.visible.iter().map(|&i| t.rows[i].pid).collect()
    }
    #[test]
    fn ram_defaults_to_descending_with_pid_ties() {
        let mut t = table();
        assert_eq!(ids(&mut t), [7,120,12]);
        t.sort_by(Column::Ram);
        assert_eq!(ids(&mut t), [12,7,120]);
    }
    #[test]
    fn name_search_ignores_case_and_spaces() {
        let mut t = table();
        t.query = "  ZeD ".into();
        assert_eq!(ids(&mut t), [120]);
        t.query = "missing".into();
        assert!(ids(&mut t).is_empty());
        t.query.clear();
        assert_eq!(ids(&mut t).len(),3);
    }
    #[test]
    fn pid_is_exact() {
        let mut t = table();
        t.query = "12".into();
        assert_eq!(ids(&mut t), [12]);
    }
    #[test]
    fn sort_by_cpu_name_and_pid() {
        let mut t = table();
        t.sort_by(Column::Cpu);
        assert_eq!(ids(&mut t), [12,120,7]);
        t.sort_by(Column::Name);
        assert_eq!(ids(&mut t), [7,12,120]);
        t.sort_by(Column::Pid);
        t.sort_by(Column::Pid);
        assert_eq!(ids(&mut t), [120,12,7]);
    }

    #[test]
    fn back_invalidates_table_without_losing_filter_or_sort() {
        let mut t = table();
        t.query = "worker".into();
        t.sort_by(Column::Name);
        t.ready = true;
        t.leave_details();
        assert!(!t.ready);
        assert!(matches!(t.column, Column::Name));
        assert_eq!(ids(&mut t), [12]);
    }

    #[test]
    fn paused_back_keeps_existing_rows_until_resume() {
        let mut t = table();
        t.paused = true;
        t.ready = true;
        t.rebuild();
        t.leave_details();
        assert!(t.paused && !t.ready);
        assert_eq!(t.visible.len(), 3);
        assert_eq!(t.rows[t.visible[0]].pid, 7);
    }
}
