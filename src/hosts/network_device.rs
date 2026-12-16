use std::fmt::Debug;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkDevice {
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub fullname: Option<String>,
    pub service: Option<String>,
}

impl NetworkDevice {
    pub fn fullname(&self) -> &str {
        self.fullname.as_deref().unwrap_or("")
    }
}
