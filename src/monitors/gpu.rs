use std::collections::{HashMap, VecDeque};

use windows::core::{PCWSTR, w};

use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};

use windows::Win32::System::Performance::*;

use crate::config::MIB;

const HISTORY_LIMIT: usize = 60;
const PDH_MORE_DATA_CODE: u32 = 0x800007D2;

pub struct GpuInfo {
    pub name: String,
    pub manufacturer: String,
    pub dedicated_memory: u64,
    pub shared_memory: u64,

    pub utilization: Option<f64>,
    pub dedicated_usage: Option<u64>,
    pub shared_usage: Option<u64>,

    pub history: VecDeque<f64>,

    luid: String,
}

pub struct GpuMonitor {
    adapters: Vec<GpuInfo>,

    query: Option<PDH_HQUERY>,
    engine_counter: Option<PDH_HCOUNTER>,
    dedicated_counter: Option<PDH_HCOUNTER>,
    shared_counter: Option<PDH_HCOUNTER>,
}

impl GpuMonitor {
    pub fn new() -> Self {
        let adapters = detect_adapters();

        let mut monitor = Self {
            adapters,

            query: None,
            engine_counter: None,
            dedicated_counter: None,
            shared_counter: None,
        };

        monitor.initialize_counters();

        monitor
    }

    fn initialize_counters(&mut self) {
        if self.adapters.is_empty() {
            return;
        }

        let mut query = PDH_HQUERY::default();

        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };

        if status != 0 {
            return;
        }

        self.query = Some(query);

        self.engine_counter = add_counter(query, w!(r"\GPU Engine(*)\Utilization Percentage"));

        self.dedicated_counter = add_counter(query, w!(r"\GPU Adapter Memory(*)\Dedicated Usage"));

        self.shared_counter = add_counter(query, w!(r"\GPU Adapter Memory(*)\Shared Usage"));

        // Establish the first measurement.
        unsafe {
            PdhCollectQueryData(query);
        }
    }

    pub fn refresh(&mut self) {
        let Some(query) = self.query else {
            return;
        };

        let status = unsafe { PdhCollectQueryData(query) };

        if status != 0 {
            for gpu in &mut self.adapters {
                gpu.utilization = None;
                gpu.dedicated_usage = None;
                gpu.shared_usage = None;
                gpu.history.clear();
            }

            return;
        }

        let engine_values = self.engine_counter.and_then(read_counter);

        let dedicated_values = self.dedicated_counter.and_then(read_counter);

        let shared_values = self.shared_counter.and_then(read_counter);

        for gpu in &mut self.adapters {
            gpu.utilization = engine_values
                .as_ref()
                .and_then(|values| calculate_utilization(values, &gpu.luid));

            gpu.dedicated_usage = dedicated_values
                .as_ref()
                .and_then(|values| calculate_memory(values, &gpu.luid));

            gpu.shared_usage = shared_values
                .as_ref()
                .and_then(|values| calculate_memory(values, &gpu.luid));

            if let Some(usage) = gpu.utilization {
                if gpu.history.len() >= HISTORY_LIMIT {
                    gpu.history.pop_front();
                }

                gpu.history.push_back(usage);
            } else {
                gpu.history.clear();
            }
        }
    }

    pub fn get_info(&self) -> &[GpuInfo] {
        &self.adapters
    }
}

// Automatically release native Windows resources.
impl Drop for GpuMonitor {
    fn drop(&mut self) {
        if let Some(query) = self.query.take() {
            unsafe {
                PdhCloseQuery(query);
            }
        }
    }
}

// Detect physical graphics adapters using DXGI.
fn detect_adapters() -> Vec<GpuInfo> {
    let mut adapters = Vec::new();

    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(factory) => factory,
        Err(_) => return adapters,
    };

    let mut index = 0;

    loop {
        let adapter = match unsafe { factory.EnumAdapters1(index) } {
            Ok(adapter) => adapter,
            Err(_) => break,
        };

        index += 1;

        let desc = match unsafe { adapter.GetDesc1() } {
            Ok(desc) => desc,
            Err(_) => continue,
        };

        // Exclude software-rendering adapters.
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }

        let name = String::from_utf16_lossy(&desc.Description)
            .trim_end_matches('\0')
            .to_string();

        let manufacturer = match desc.VendorId {
            0x8086 => "Intel",
            0x10DE => "NVIDIA",
            0x1002 => "AMD",
            0x1414 => "Microsoft",
            _ => "Unknown",
        }
        .to_string();

        let luid = format!(
            "luid_0x{:08x}_0x{:08x}",
            desc.AdapterLuid.HighPart as u32, desc.AdapterLuid.LowPart,
        );

        adapters.push(GpuInfo {
            name,
            manufacturer,

            dedicated_memory: desc.DedicatedVideoMemory as u64,

            shared_memory: desc.SharedSystemMemory as u64,

            utilization: None,
            dedicated_usage: None,
            shared_usage: None,

            history: VecDeque::with_capacity(HISTORY_LIMIT),

            luid,
        });
    }

    adapters
}

// Register a Windows performance counter.
fn add_counter(query: PDH_HQUERY, path: PCWSTR) -> Option<PDH_HCOUNTER> {
    let mut counter = PDH_HCOUNTER::default();

    let status = unsafe { PdhAddEnglishCounterW(query, path, 0, &mut counter) };

    if status == 0 { Some(counter) } else { None }
}

// Retrieve all instances of a performance counter.
fn read_counter(counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
    let mut buffer_size = 0u32;
    let mut item_count = 0u32;

    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut buffer_size,
            &mut item_count,
            None,
        )
    };

    if status == 0 && item_count == 0 {
        return Some(Vec::new());
    }

    if status != PDH_MORE_DATA_CODE || buffer_size == 0 {
        return None;
    }

    // Use properly aligned storage for native structures.
    let item_size = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();

    let capacity = (buffer_size as usize).div_ceil(item_size);

    let mut buffer = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); capacity];

    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut buffer_size,
            &mut item_count,
            Some(buffer.as_mut_ptr()),
        )
    };

    if status != 0 || item_count as usize > buffer.len() {
        return None;
    }

    let mut values = Vec::new();

    for item in buffer.iter().take(item_count as usize) {
        let status = item.FmtValue.CStatus;

        // Valid data or newly collected data.
        if status != 0 && status != 1 {
            continue;
        }

        let value = unsafe { item.FmtValue.Anonymous.doubleValue };

        if !value.is_finite() || value < 0.0 {
            continue;
        }

        let name = match unsafe { item.szName.to_string() } {
            Ok(name) => name.to_lowercase(),
            Err(_) => continue,
        };

        values.push((name, value));
    }

    Some(values)
}

// Calculate utilization of the busiest GPU engine.
fn calculate_utilization(values: &[(String, f64)], luid: &str) -> Option<f64> {
    let mut engines: HashMap<String, f64> = HashMap::new();

    for (name, usage) in values {
        let Some(position) = name.find(luid) else {
            continue;
        };

        // Remove the process-specific prefix so
        // utilization can be grouped by GPU engine.
        let engine = name[position..].to_string();

        *engines.entry(engine).or_insert(0.0) += usage;
    }

    engines
        .values()
        .copied()
        .reduce(f64::max)
        .map(|usage| usage.clamp(0.0, 100.0))
}

// Calculate adapter-level memory usage.
fn calculate_memory(values: &[(String, f64)], luid: &str) -> Option<u64> {
    let mut total = 0.0;
    let mut found = false;

    for (name, value) in values {
        if name.contains(luid) {
            total += value;
            found = true;
        }
    }

    if found { Some(total as u64) } else { None }
}

// Format GPU memory measurements.
pub fn format_gpu_memory(bytes: u64) -> String {
    format!("{:.2} MiB", bytes as f64 / MIB)
}
