use crate::ui::icons::NETWORK_ICON;
use std::fmt::Debug;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NetworkSidebarItem {
    pub label: String,
    pub icon_unicode: char,
}

impl Default for NetworkSidebarItem {
    fn default() -> Self {
        Self {
            label: "Network".to_string(),
            icon_unicode: NETWORK_ICON,
        }
    }
}
