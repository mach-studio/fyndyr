use crate::app::message::{InfoMessage, Message};
use crate::ui::context_menu::item::ContextMenuItem;
use crate::ui::host::info::HostInfo;
use crate::ui::host::sidebar_item::HostSidebarItem;
use crate::ui::icons::GET_FILE_INFO_ICON;
use crate::ui::info::overlay::InfoOverlay;
use crate::utils::{format_date_long, format_size, format_time};
use sysinfo::System;

pub fn host_context_menu(item: &HostSidebarItem) -> Vec<ContextMenuItem> {
    let mut menu = vec![];
    if !item.is_local() {
        menu.push(ContextMenuItem::Action {
            label: "Remove From Sidebar".to_string(),
            action: Box::new(Message::RemoveRemoteHost { item: item.clone() }),
            icon_unicode: Some(GET_FILE_INFO_ICON),
            enabled: true,
        });
        menu.push(ContextMenuItem::Separator);
    }

    let info = if item.is_local() {
        let sys = System::new_all().ok();
        HostInfo {
            host: item.label.clone(),
            architecture: System::cpu_arch(),
            cores: sys.as_ref().map_or(0, |s| s.cpus().len()).to_string(),
            total_memory: format_size(sys.as_ref().map_or(0, System::total_memory)),
            os: System::long_os_version().unwrap_or_default(),
            kernel: System::kernel_long_version().unwrap_or_default(),
            used_memory: format_size(sys.as_ref().map_or(0, System::used_memory)),
            boot_time: format_date_long(System::boot_time().unwrap_or_default() as i64),
            uptime: format_time(System::uptime().unwrap_or_default()),
            remote: None,
        }
    } else {
        let unknown = crate::hosts::host_info::UNKNOWN.to_string();
        HostInfo {
            host: item.label.clone(),
            architecture: unknown.clone(),
            cores: unknown.clone(),
            total_memory: unknown.clone(),
            os: unknown.clone(),
            kernel: unknown.clone(),
            used_memory: unknown.clone(),
            boot_time: unknown.clone(),
            uptime: unknown,
            remote: Some(item.ip.clone()),
        }
    };

    menu.push(ContextMenuItem::Action {
        label: "Get Info".to_string(),
        action: Box::new(Message::Info(InfoMessage::Open {
            overlay: InfoOverlay::Host(info),
        })),
        icon_unicode: Some(GET_FILE_INFO_ICON),
        enabled: true,
    });

    menu
}
