use crate::config::GIB;
use sysinfo::System;

pub struct MemoryInfo {
    pub total: f64,
    pub used: f64,
    pub available: f64,
    pub usage_percentage: f64,
    pub total_swap: f64,
    pub used_swap: f64,
}

pub fn get_memory_info(sys: &System) -> MemoryInfo {
    let total = sys.total_memory();
    let used = sys.used_memory();

    let percentage = if total > 0 {
        used as f64 / total as f64 * 100.0
    } else {
        0.0
    };

    MemoryInfo {
        total: total as f64 / GIB,
        used: used as f64 / GIB,
        available: sys.available_memory() as f64 / GIB,
        usage_percentage: percentage,
        total_swap: sys.total_swap() as f64 / GIB,
        used_swap: sys.used_swap() as f64 / GIB,
    }
}
