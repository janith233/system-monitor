use crate::config::GIB;
use sysinfo::Disks;

pub struct DiskInfo {
    pub name: String,
    pub total: f64,
    pub used: f64,
    pub available: f64,
    pub usage_percentage: f64,
}

pub fn get_storage_info(disks: &Disks) -> Vec<DiskInfo> {
    let mut disk_list = Vec::new();

    for disk in disks {
        let total = disk.total_space();
        let available = disk.available_space();
        let used = total.saturating_sub(available);

        let percentage = if total > 0 {
            used as f64 / total as f64 * 100.0
        } else {
            0.0
        };

        disk_list.push(DiskInfo {
            name: disk.mount_point().display().to_string(),
            total: total as f64 / GIB,
            used: used as f64 / GIB,
            available: available as f64 / GIB,
            usage_percentage: percentage,
        });
    }

    disk_list
}
