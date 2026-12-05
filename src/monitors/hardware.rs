use sysinfo::System;

// Static hardware information
pub struct HardwareInfo {
    pub cpu_brand: String,
    pub cpu_vendor: String,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
    pub architecture: String,
}

// Retrieve hardware specifications
pub fn get_hardware_info(sys: &System) -> HardwareInfo {
    let cpu = sys.cpus().first();

    HardwareInfo {
        cpu_brand: cpu
            .map(|cpu| cpu.brand().to_string())
            .unwrap_or_else(|| "Unknown".to_string()),

        cpu_vendor: cpu
            .map(|cpu| cpu.vendor_id().to_string())
            .unwrap_or_else(|| "Unknown".to_string()),

        physical_cores: System::physical_core_count().ok(),

        logical_cores: sys.cpus().len(),

        architecture: std::env::consts::ARCH.to_string(),
    }
}

// Retrieve and format system uptime
pub fn get_uptime() -> String {
    let total_seconds = match System::uptime() {
        Ok(seconds) => seconds,
        Err(_) => return "Unavailable".to_string(),
    };

    let days = total_seconds / 86400;
    let hours = (total_seconds % 86400) / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;

    format!("{}d {:02}h {:02}m {:02}s", days, hours, minutes, seconds)
}
