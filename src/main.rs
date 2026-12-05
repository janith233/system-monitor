mod config;
mod dashboard;
mod monitors;

use std::thread;
use std::time::{Duration, Instant};

use sysinfo::{Disks, Networks, System};

use config::{PROCESS_REFRESH_INTERVAL, REFRESH_INTERVAL, STORAGE_REFRESH_INTERVAL};

use monitors::{
    cpu::get_cpu_info,
    memory::get_memory_info,
    network::get_network_info,
    process::{get_process_info, refresh_processes},
    storage::get_storage_info,
    system::get_system_info,
};

fn main() {
    let mut sys = System::new().expect("Failed to initialize system");

    let mut disks = Disks::new_with_refreshed_list().expect("Failed to retrieve disks");

    let mut networks = Networks::new_with_refreshed_list().expect("Failed to retrieve networks");

    // Retrieve static system information once.
    let system_info = get_system_info();

    sys.refresh_cpu_usage();
    sys.refresh_memory();
    refresh_processes(&mut sys);

    let mut storage_info = get_storage_info(&disks);
    let mut process_info = get_process_info(&sys);

    let mut last_network_update = Instant::now();
    let mut last_storage_update = Instant::now();
    let mut last_process_update = Instant::now();

    loop {
        thread::sleep(Duration::from_secs(REFRESH_INTERVAL));

        // Refresh CPU and memory every second.
        sys.refresh_cpu_usage();
        sys.refresh_memory();

        let cpu_info = get_cpu_info(&sys);
        let memory_info = get_memory_info(&sys);

        // Refresh network information.
        networks.refresh(true);

        let now = Instant::now();

        let elapsed = now.duration_since(last_network_update).as_secs_f64();

        last_network_update = now;

        let network_info = get_network_info(&networks, elapsed);

        // Refresh storage every 10 seconds.
        if last_storage_update.elapsed() >= Duration::from_secs(STORAGE_REFRESH_INTERVAL) {
            disks.refresh(true);
            storage_info = get_storage_info(&disks);
            last_storage_update = Instant::now();
        }

        // Refresh processes every 3 seconds.
        if last_process_update.elapsed() >= Duration::from_secs(PROCESS_REFRESH_INTERVAL) {
            refresh_processes(&mut sys);
            process_info = get_process_info(&sys);
            last_process_update = Instant::now();
        }

        // Render all collected information.
        dashboard::render(
            &system_info,
            &cpu_info,
            &memory_info,
            &storage_info,
            &network_info,
            &process_info,
        );
    }
}
