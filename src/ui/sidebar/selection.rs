use std::fmt::Debug;
use uuid::Uuid;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SidebarSelection {
    Favorite(usize),
    Trash,
    Host,
    RemoteHost(Uuid),
    Network,
}
