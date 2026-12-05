use std::io::{Write, stdout};

use crossterm::{
    cursor::MoveTo,
    execute,
    terminal::{Clear, ClearType},
};

use crate::monitors::{
    cpu::CpuInfo, memory::MemoryInfo, network::NetworkInfo, process::ProcessInfo,
    storage::DiskInfo, system::SystemInfo,
};

pub fn clear_screen() {
    execute!(stdout(), Clear(ClearType::All), MoveTo(0, 0)).expect("Failed to clear terminal");
}

pub fn render(
    system: &SystemInfo,
    cpu: &CpuInfo,
    memory: &MemoryInfo,
    disks: &[DiskInfo],
    networks: &[NetworkInfo],
    processes: &[ProcessInfo],
) {
    clear_screen();

    println!("================================");
    println!("       LIVE SYSTEM MONITOR");
    println!("================================");

    println!("OS: {}", system.os_name);
    println!("Version: {}", system.os_version);
    println!("Kernel: {}", system.kernel_version);
    println!("Host: {}", system.host_name);

    println!("\n--- CPU INFORMATION ---");

    println!("Logical CPUs: {}", cpu.logical_cores);
    println!("CPU Usage: {:.2}%", cpu.usage);

    println!("\n--- MEMORY INFORMATION ---");

    println!("Total RAM: {:.2} GiB", memory.total);
    println!("Used RAM: {:.2} GiB", memory.used);
    println!("Available RAM: {:.2} GiB", memory.available);
    println!("RAM Usage: {:.2}%", memory.usage_percentage);
    println!("Total Swap: {:.2} GiB", memory.total_swap);
    println!("Used Swap: {:.2} GiB", memory.used_swap);

    println!("\n--- STORAGE INFORMATION ---");

    for disk in disks {
        println!("Drive: {}", disk.name);
        println!("Total: {:.2} GiB", disk.total);
        println!("Used: {:.2} GiB", disk.used);
        println!("Available: {:.2} GiB", disk.available);
        println!("Usage: {:.2}%", disk.usage_percentage);
    }

    println!("\n--- NETWORK INFORMATION ---");

    for network in networks {
        println!("Interface: {}", network.interface);

        println!("Download: {:.2} KiB/s", network.download_speed);

        println!("Upload: {:.2} KiB/s", network.upload_speed);
    }

    println!("\n--- TOP PROCESSES BY RAM ---");

    println!(
        "{:<8} {:<25} {:>10} {:>12}",
        "PID", "NAME", "CPU (%)", "RAM (MiB)"
    );

    for process in processes {
        println!(
            "{:<8} {:<25.25} {:>10.2} {:>12.2}",
            process.pid, process.name, process.cpu_usage, process.memory_usage
        );
    }

    println!("\nPress Ctrl+C to exit.");

    stdout().flush().unwrap();
}
