use crate::hosts::drive::Drive;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct HostInfo {
    pub host: String,
    pub architecture: String,
    pub cores: String,
    pub total_memory: String,
    pub os: String,
    pub kernel: String,
    pub used_memory: String,
    pub boot_time: String,
    pub uptime: String,
    /// The remote host's key in `Fyndyr::host_connections`; `None` for this computer.
    pub remote: Option<String>,
}

/// Disk Utility's Info for one volume of a host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DriveInfo {
    /// The host's name (or address).
    pub host: String,
    pub is_local: bool,
    pub drive: Drive,
}
