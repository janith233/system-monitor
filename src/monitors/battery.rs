use battery::{Battery, Manager};

use battery::units::{
    electric_potential::volt, energy::watt_hour, power::watt, ratio::percent, time::second,
};

pub struct BatteryInfo {
    pub percentage: f32,
    pub health: Option<f32>,
    pub state: String,
    pub design_capacity: f32,
    pub full_capacity: f32,
    pub current_energy: f32,
    pub voltage: f32,
    pub power_rate: f32,
    pub cycle_count: Option<u32>,
    pub time_remaining: Option<String>,
}

pub struct BatteryMonitor {
    manager: Manager,
    battery: Battery,
}

impl BatteryMonitor {
    pub fn new() -> Option<Self> {
        let manager = Manager::new().ok()?;

        let battery = manager.batteries().ok()?.find_map(|result| result.ok())?;

        Some(Self { manager, battery })
    }

    pub fn refresh(&mut self) -> Option<BatteryInfo> {
        self.manager.refresh(&mut self.battery).ok()?;

        Some(self.get_info())
    }

    pub fn get_info(&self) -> BatteryInfo {
        let battery = &self.battery;

        let design_capacity = battery.energy_full_design().get::<watt_hour>();

        let full_capacity = battery.energy_full().get::<watt_hour>();

        let health = if design_capacity > 0.0 && full_capacity > 0.0 {
            Some(full_capacity / design_capacity * 100.0)
        } else {
            None
        };

        let time_remaining = battery
            .time_to_empty()
            .or_else(|| battery.time_to_full())
            .map(|time| format_time(time.get::<second>()));

        BatteryInfo {
            percentage: battery.state_of_charge().get::<percent>(),

            health,

            state: format!("{:?}", battery.state()),

            design_capacity,

            full_capacity,

            current_energy: battery.energy().get::<watt_hour>(),

            voltage: battery.voltage().get::<volt>(),

            power_rate: battery.energy_rate().get::<watt>(),

            cycle_count: battery.cycle_count(),

            time_remaining,
        }
    }
}

fn format_time(seconds: f32) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "Unavailable".to_string();
    }

    let seconds = seconds as u64;

    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;

    format!("{}h {}m", hours, minutes)
}
