//! GPUI-Ansichten und Theme.

mod app;
mod attachments;
mod avatars;
mod background;
mod crypto;
pub mod demo;
mod format;
mod login;
mod message_body;
mod new_chat;
mod notify;
mod room_settings;
mod rooms;
mod search;
mod settings;
mod spaces;
pub mod state;
mod theme;
mod themes;
mod timeline;
mod widgets;

pub use app::{CommandSink, run};
