use sysinfo::System;

pub struct CpuInfo {
    pub logical_cores: usize,
    pub usage: f32,
}

pub fn get_cpu_info(sys: &System) -> CpuInfo {
    CpuInfo {
        logical_cores: sys.cpus().len(),
        usage: sys.global_cpu_usage(),
    }
}
