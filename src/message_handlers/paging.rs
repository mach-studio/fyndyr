//! Page Up and Page Down scroll the shown folder by one screenful; Home and End scroll to its top and bottom.
//! As in Finder, the selection does not move.
use crate::app::{message::Message, model::Fyndyr};
use crate::ui::path::path_type::PathType;
use crate::ui::table::rows::ScrollWindow;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::operation::scrollable::{AbsoluteOffset, RelativeOffset};
use iced::widget::operation::{self, Animation};
use iced::widget::Id;
use iced::Task;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageScroll {
    Up,
    Down,
    Top,
    Bottom,
}

impl PageScroll {
    /// Returns whether this is a paging key without Command/Ctrl or Alt (Shift is allowed, as in Finder).
    pub fn for_key(key: &Key, modifiers: Modifiers) -> Option<Self> {
        if modifiers.command() || modifiers.control() || modifiers.alt() || modifiers.logo() {
            return None;
        }
        match key {
            Key::Named(Named::PageUp) => Some(Self::Up),
            Key::Named(Named::PageDown) => Some(Self::Down),
            Key::Named(Named::Home) => Some(Self::Top),
            Key::Named(Named::End) => Some(Self::Bottom),
            _ => None,
        }
    }
}

/// Returns the scrollable showing the current folder or search results, and its last reported scroll position.
pub fn paging_target(model: &Fyndyr) -> Option<(Id, ScrollWindow)> {
    let searching = model.search.is_active();
    match model.path_type {
        PathType::Column => crate::message_handlers::columns::paging_target(model),
        PathType::Icon if searching => Some((
            model.search.icon_results_id.clone(),
            model.search.icon_scroll,
        )),
        PathType::Icon => Some((model.icon_id.clone(), model.icon_scroll)),
        PathType::List if searching => Some((model.search.results_id.clone(), model.search.scroll)),
        PathType::List => Some((model.list_id.clone(), model.list_scroll)),
    }
}

/// Returns how far one Page Up/Down goes: the view's height, or the window's before the view reports its size.
pub fn page_height(window: ScrollWindow, model: &Fyndyr) -> f32 {
    if window.viewport_height > 0.0 {
        window.viewport_height
    } else {
        model.window_size.height
    }
}

pub fn page_scroll(scroll: PageScroll, model: &mut Fyndyr) -> Task<Message> {
    let Some((id, window)) = paging_target(model) else {
        return Task::none();
    };
    match scroll {
        PageScroll::Up | PageScroll::Down => {
            let page = page_height(window, model);
            let y = if scroll == PageScroll::Up {
                -page
            } else {
                page
            };
            operation::scrollable::scroll_by(id, AbsoluteOffset { x: 0.0, y }, Animation::Instant)
        }
        PageScroll::Top => {
            operation::scrollable::snap_to(id, RelativeOffset::START, Animation::Instant)
        }
        PageScroll::Bottom => {
            operation::scrollable::snap_to(id, RelativeOffset::END, Animation::Instant)
        }
    }
}
