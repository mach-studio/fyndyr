use crate::hosts::host::{is_local_ip, Host};
use crate::ui::icons::LOCAL_HOST_ICON;
use std::fmt::{Debug, Display, Formatter, Result};
use sysinfo::System;
use uuid::Uuid;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostSidebarItem {
    pub id: Uuid,
    pub label: String,
    pub icon_unicode: char,
    /// The host's key in `Fyndyr::host_connections`.
    pub ip: String,
}

impl HostSidebarItem {
    pub fn is_local(&self) -> bool {
        is_local_ip(&self.ip)
    }
}

impl Default for HostSidebarItem {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            label: System::host_name().unwrap_or("localhost".to_string()),
            icon_unicode: LOCAL_HOST_ICON,
            ip: Host::local().ip,
        }
    }
}

impl Display for HostSidebarItem {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        write!(f, "{} {}", self.label, self.ip)
    }
}
