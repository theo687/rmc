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
mod room_widgets;
mod rooms;
mod search;
mod settings;
mod slash;
mod spaces;
pub mod state;
mod theme;
mod themes;
mod timeline;
mod update;
mod viewer;
mod webview;
mod widgets;
#[cfg(windows)]
mod windows_shell;

pub use app::{CommandSink, run};
