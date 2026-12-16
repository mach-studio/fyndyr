use crate::app::message::{InfoMessage, Message};
use crate::ui::context_menu::item::ContextMenuItem;
use crate::ui::icons::NETWORK_ICON;
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::network::info::NetworkInfo;
use crate::ui::network::sidebar_item::NetworkSidebarItem;

pub fn network_context_menu(item: &NetworkSidebarItem) -> Vec<ContextMenuItem> {
    vec![ContextMenuItem::Action {
        label: "Get Info".to_string(),
        action: Box::new(Message::Info(InfoMessage::Open {
            overlay: InfoOverlay::Network(NetworkInfo {
                kind: item.label.clone(),
            }),
        })),
        icon_unicode: Some(NETWORK_ICON),
        enabled: true,
    }]
}
