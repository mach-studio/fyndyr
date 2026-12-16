use crate::app::message::Message;

#[derive(Clone, Debug)]
pub enum ContextMenuItem {
    Action {
        label: String,
        action: Box<Message>,
        icon_unicode: Option<char>,
        enabled: bool,
    },
    SubMenu {
        label: String,
        icon_unicode: Option<char>,
        items: Vec<ContextMenuItem>,
        enabled: bool,
    },
    Separator,
}
