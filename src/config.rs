pub const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
pub const MIB: f64 = 1024.0 * 1024.0;
pub const KIB: f64 = 1024.0;
pub const REFRESH_INTERVAL: u64 = 1;
pub const STORAGE_REFRESH_INTERVAL: u64 = 10;
pub const PROCESS_REFRESH_INTERVAL: u64 = 3;
pub const HARDWARE_REFRESH_INTERVAL: u64 = 5;
pub const BATTERY_REFRESH_INTERVAL: u64 = 10;
pub const TEMPERATURE_REFRESH_INTERVAL: u64 = 5;
pub const GPU_REFRESH_INTERVAL: u64 = 2;
pub const MAX_PROCESSES: usize = 5;

// The sensor reader resolves this relative to the user's home folder.
pub const SENSOR_FOLDER: &str = "Documents/hardware";
pub const SENSOR_STALE_SECONDS: u64 = 20;
