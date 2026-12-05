use sysinfo::Components;

pub struct TemperatureInfo {
    pub label: String,
    pub temperature: Option<f32>,
    pub critical: Option<f32>,
}

pub struct TemperatureMonitor {
    components: Components,
}

impl TemperatureMonitor {
    pub fn new() -> Option<Self> {
        let components = Components::new_with_refreshed_list().ok()?;

        Some(Self { components })
    }

    pub fn refresh(&mut self) -> Vec<TemperatureInfo> {
        let _ = self.components.refresh(true);

        self.get_info()
    }

    pub fn get_info(&self) -> Vec<TemperatureInfo> {
        self.components
            .iter()
            .map(|component| TemperatureInfo {
                label: component.label().to_string(),

                temperature: component.temperature(),

                critical: component.critical(),
            })
            .collect()
    }
}
