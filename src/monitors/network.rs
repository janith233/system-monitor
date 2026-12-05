use crate::config::KIB;
use sysinfo::Networks;

pub struct NetworkInfo {
    pub interface: String,
    pub download_speed: f64,
    pub upload_speed: f64,
}

pub fn get_network_info(networks: &Networks, elapsed: f64) -> Vec<NetworkInfo> {
    let mut network_list = Vec::new();

    for (interface, data) in networks {
        let download = data.received() as f64 / elapsed / KIB;

        let upload = data.transmitted() as f64 / elapsed / KIB;

        network_list.push(NetworkInfo {
            interface: interface.display().to_string(),
            download_speed: download,
            upload_speed: upload,
        });
    }

    network_list
}
