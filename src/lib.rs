// House rule: no bare unwrap() in the app. Set here, not in Cargo.toml, so integration tests aren't covered.
#![warn(clippy::unwrap_used)]

pub mod app;
pub mod file_systems;
pub mod hosts;
pub mod message_handlers;
pub mod services;
pub mod ui;
pub mod utils;
