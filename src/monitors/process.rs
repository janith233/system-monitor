use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use crate::config::{MAX_PROCESSES, MIB};

pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_usage: f32,
    pub memory_usage: f64,
}

pub fn refresh_processes(sys: &mut System) {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
}

pub fn get_process_info(sys: &System) -> Vec<ProcessInfo> {
    let mut processes: Vec<_> = sys.processes().values().collect();

    processes.sort_unstable_by_key(|process| std::cmp::Reverse(process.memory()));

    processes
        .iter()
        .take(MAX_PROCESSES)
        .map(|process| ProcessInfo {
            pid: process.pid().as_u32(),
            name: process.name().to_string_lossy().into_owned(),
            cpu_usage: process.cpu_usage(),
            memory_usage: process.memory() as f64 / MIB,
        })
        .collect()
}
