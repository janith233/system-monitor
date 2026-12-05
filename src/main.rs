use std::io::{Write, stdout};
use std::thread;
use std::time::{Duration, Instant};

use crossterm::{
    cursor::MoveTo,
    execute,
    terminal::{Clear, ClearType},
};

use sysinfo::{Disks, Networks, System};

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const KIB: f64 = 1024.0;
const REFRESH_INTERVAL: u64 = 1;

fn main() {
    let mut sys = System::new().expect("Failed to initialize system");

    let disks = Disks::new_with_refreshed_list().expect("Failed to retrieve disks");

    let mut networks = Networks::new_with_refreshed_list().expect("Failed to retrieve networks");

    sys.refresh_cpu_usage();

    let mut last_update = Instant::now();

    loop {
        thread::sleep(Duration::from_secs(REFRESH_INTERVAL));

        sys.refresh_cpu_usage();
        sys.refresh_memory();

        networks.refresh(true);

        let elapsed = last_update.elapsed().as_secs_f64();
        last_update = Instant::now();

        clear_screen();

        print_system_info();
        print_cpu_info(&sys);
        print_memory_info(&sys);
        print_storage_info(&disks);
        print_network_info(&networks, elapsed);

        println!("\nRefresh interval: 1 second");
        println!("Press Ctrl+C to exit.");

        stdout().flush().unwrap();
    }
}

fn clear_screen() {
    execute!(stdout(), Clear(ClearType::All), MoveTo(0, 0)).expect("Failed to clear terminal");
}

fn print_system_info() {
    println!("================================");
    println!("      LIVE SYSTEM MONITOR");
    println!("================================");

    println!("Operating System: {}", System::name().unwrap_or_default());

    println!("OS Version: {}", System::os_version().unwrap_or_default());

    println!("Host Name: {}", System::host_name().unwrap_or_default());
}

fn print_cpu_info(sys: &System) {
    println!("\n--- CPU INFORMATION ---");

    println!("Logical CPUs: {}", sys.cpus().len());
    println!("CPU Usage: {:.2}%", sys.global_cpu_usage());
}

fn print_memory_info(sys: &System) {
    let total = sys.total_memory();
    let used = sys.used_memory();
    let available = sys.available_memory();

    let percentage = if total > 0 {
        used as f64 / total as f64 * 100.0
    } else {
        0.0
    };

    println!("\n--- MEMORY INFORMATION ---");

    println!("Total RAM: {:.2} GiB", total as f64 / GIB);
    println!("Used RAM: {:.2} GiB", used as f64 / GIB);
    println!("Available RAM: {:.2} GiB", available as f64 / GIB);
    println!("RAM Usage: {:.2}%", percentage);

    println!("Total Swap: {:.2} GiB", sys.total_swap() as f64 / GIB);
    println!("Used Swap: {:.2} GiB", sys.used_swap() as f64 / GIB);
}

fn print_storage_info(disks: &Disks) {
    println!("\n--- STORAGE INFORMATION ---");

    for disk in disks {
        let total = disk.total_space();
        let available = disk.available_space();
        let used = total.saturating_sub(available);

        println!("Drive: {}", disk.mount_point().display());
        println!("Total: {:.2} GiB", total as f64 / GIB);
        println!("Used: {:.2} GiB", used as f64 / GIB);
        println!("Available: {:.2} GiB", available as f64 / GIB);
    }
}

fn print_network_info(networks: &Networks, elapsed: f64) {
    println!("\n--- NETWORK INFORMATION ---");

    for (interface, data) in networks {
        let download = data.received() as f64 / elapsed / KIB;
        let upload = data.transmitted() as f64 / elapsed / KIB;

        println!("Interface: {}", interface.display());
        println!("Download: {:.2} KiB/s", download);
        println!("Upload: {:.2} KiB/s", upload);
        println!("------------------------");
    }
}
