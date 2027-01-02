//! SDK-Anbindung des Clients. Ohne UI-Abhängigkeit.
//!
//! Die Oberfläche startet den Kern mit [`start`], schickt [`Command`]s und
//! erhält [`CoreEvent`]s. Alles läuft auf einer eigenen Tokio-Runtime; der
//! Empfänger lässt sich aus jedem Executor awaiten.

// Die verschachtelten Futures des SDK sprengen sonst das Standardlimit.
#![recursion_limit = "256"]

mod crypto;
mod engine;
mod html;
mod markdown;
mod media;
mod mentions;
mod new_chat;
mod notify;
mod room_details;
mod rooms;
mod search;
mod slash;
mod spaces;
mod store;
mod svg;
mod timeline;
mod types;
mod update;
mod widgets;

use std::thread;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

pub use html::{
    MentionMarks, SPOILER_LINK, display_html, has_inline_code, is_safe_link, plain_html,
};
pub use markdown::markdown_html;
pub use mentions::MentionNames;
pub use slash::{SLASH_COMMANDS, Slash, SlashCommand, parse_slash, slash_suggestions};
pub use timeline::redacted_text;
pub use types::*;
pub use update::{can_self_update, current_version, launch_installer};
pub use widgets::check_widget_url;

/// Sendeseite zum Kern. Wird der letzte Handle verworfen, beendet sich der Kern.
#[derive(Clone, Debug)]
pub struct CoreHandle {
    commands: UnboundedSender<Command>,
}

impl CoreHandle {
    /// Übergibt einen Auftrag, ohne zu blockieren. Liefert `false`, wenn der
    /// Kern bereits beendet ist.
    pub fn send(&self, command: Command) -> bool {
        self.commands.send(command).is_ok()
    }
}

/// Startet den Kern in einem eigenen Thread. Der Empfänger liefert `None`,
/// sobald der Kern beendet ist.
pub fn start(config: CoreConfig) -> (CoreHandle, UnboundedReceiver<CoreEvent>) {
    let (commands, command_rx) = unbounded_channel();
    let (events, event_rx) = unbounded_channel();
    thread::Builder::new()
        .name("rmc-core".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build();
            match runtime {
                Ok(runtime) => runtime.block_on(engine::run(config, command_rx, events)),
                Err(error) => {
                    let _ = events.send(CoreEvent::Error {
                        message: format!("Runtime konnte nicht starten: {error}"),
                    });
                }
            }
        })
        .expect("Kern-Thread konnte nicht gestartet werden");
    (CoreHandle { commands }, event_rx)
}
