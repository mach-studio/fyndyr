use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::message_handlers::entry::{entry_entered, entry_exit};
use crate::message_handlers::favorite::{favorite_entered, favorite_exit};
use crate::message_handlers::host::{host_entered, host_exit};
use crate::message_handlers::network::{network_entered, network_exit};
use crate::message_handlers::trash::{trash_entered, trash_exit};
use crate::ui::hover::event::HoverEvent;
use crate::ui::hover::target::HoverTarget;
use iced::Task;

pub fn hover(target: HoverTarget, event: HoverEvent, model: &mut Fyndyr) -> Task<Message> {
    match (target, event) {
        (HoverTarget::Favorite(index), HoverEvent::Enter) => favorite_entered(index, model),
        (HoverTarget::Favorite(index), HoverEvent::Exit) => favorite_exit(index, model),
        (HoverTarget::Host(ip), HoverEvent::Enter) => host_entered(ip, model),
        (HoverTarget::Host(_), HoverEvent::Exit) => host_exit(model),
        (HoverTarget::Network, HoverEvent::Enter) => network_entered(model),
        (HoverTarget::Network, HoverEvent::Exit) => network_exit(model),
        (HoverTarget::Trash, HoverEvent::Enter) => trash_entered(model),
        (HoverTarget::Trash, HoverEvent::Exit) => trash_exit(model),
        (HoverTarget::Entry(entry), HoverEvent::Enter) => entry_entered(entry, model),
        (HoverTarget::Entry(entry), HoverEvent::Exit) => entry_exit(entry, model),
        (HoverTarget::List, event) => {
            model.list_hover = matches!(event, HoverEvent::Enter);
            model.autoscroll = None;
            Task::none()
        }
        (HoverTarget::PathSegment(path), HoverEvent::Enter) => {
            model.path_segment_hover = Some(path);
            Task::none()
        }
        (HoverTarget::PathSegment(path), HoverEvent::Exit) => {
            if model.path_segment_hover.as_ref() == Some(&path) {
                model.path_segment_hover = None;
            }
            Task::none()
        }
        (HoverTarget::Drive(mount_point), HoverEvent::Enter) => {
            model.drive_hover = Some(mount_point);
            Task::none()
        }
        (HoverTarget::Drive(mount_point), HoverEvent::Exit) => {
            if model.drive_hover.as_ref() == Some(&mount_point) {
                model.drive_hover = None;
            }
            Task::none()
        }
    }
}
