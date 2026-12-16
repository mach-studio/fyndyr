use crate::hosts::drive::Drive;
use crate::hosts::network_device::NetworkDevice;
use std::fmt::Debug;
use sysinfo::System;

/// A host on the local network.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Host {
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub active_drive: Drive,
    pub drives: Vec<Drive>,
}

impl Host {
    pub fn is_local(&self) -> bool {
        is_local_ip(&self.ip)
    }

    pub fn local() -> Self {
        Self {
            name: System::host_name().unwrap_or_default(),
            ip: "127.0.0.1".into(),
            port: 22,
            ..Default::default()
        }
    }
}

pub fn is_local_ip(ip: &str) -> bool {
    ip == "localhost" || ip == "127.0.0.1"
}

impl From<&NetworkDevice> for Host {
    fn from(device: &NetworkDevice) -> Self {
        Self {
            name: device
                .name
                .replace("._tcp.local.", "")
                .replace(".local.", ""),
            ip: device.ip.clone(),
            port: device.port,
            ..Default::default()
        }
    }
}
