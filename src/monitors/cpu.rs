use sysinfo::System;

// Individual logical processor information
pub struct CoreInfo {
    pub index: usize,
    pub usage: f32,
    pub frequency: u64,
}

// Overall CPU information
pub struct CpuInfo {
    pub logical_cores: usize,
    pub usage: f32,
    pub average_frequency: u64,
    pub cores: Vec<CoreInfo>,
}

// Retrieve CPU information
pub fn get_cpu_info(sys: &System) -> CpuInfo {
    let cores: Vec<CoreInfo> = sys
        .cpus()
        .iter()
        .enumerate()
        .map(|(index, cpu)| CoreInfo {
            index,
            usage: cpu.usage(),
            frequency: cpu.frequency(),
        })
        .collect();

    // Calculate average reported CPU frequency
    let mut total_frequency = 0;
    let mut valid_count = 0;

    for core in &cores {
        if core.frequency > 0 {
            total_frequency += core.frequency;
            valid_count += 1;
        }
    }

    let average_frequency = if valid_count > 0 {
        total_frequency / valid_count
    } else {
        0
    };

    CpuInfo {
        logical_cores: sys.cpus().len(),
        usage: sys.global_cpu_usage(),
        average_frequency,
        cores,
    }
}
