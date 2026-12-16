use crate::ui::context_menu::item::ContextMenuItem;
use iced::Point;

#[derive(Clone, Debug)]
pub struct ContextMenuState {
    pub position: Point,
    pub items: Vec<ContextMenuItem>,
    pub active_submenu: Option<usize>,
}
