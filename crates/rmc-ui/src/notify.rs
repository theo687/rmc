//! Desktop-Benachrichtigungen.

use gpui_kit::*;
use rmc_core::Notification;

use crate::{app::AppView, settings::Settings};

const BODY_LIMIT: usize = 200;

/// Titel und Text nach den Einstellungen.
fn content(settings: &Settings, notification: &Notification) -> (String, String) {
    if !settings.preview {
        return ("Matrix".into(), "Neue Nachricht".into());
    }
    let Notification {
        room_name,
        sender_name,
        body,
        is_mention,
        ..
    } = notification;
    let title = match (sender_name == room_name, *is_mention) {
        (true, false) => room_name.clone(),
        (true, true) => format!("{room_name} hat dich erwähnt"),
        (false, false) => format!("{sender_name} in {room_name}"),
        (false, true) => format!("{sender_name} hat dich in {room_name} erwähnt"),
    };
    let mut text: String = body.chars().take(BODY_LIMIT).collect();
    if text.len() < body.len() {
        text.push('…');
    }
    (title, text)
}

/// Linux-Benachrichtigungsdienste lesen den Text als Markup; fremde Inhalte
/// dürfen dort keine Links oder Bilder erzeugen.
fn escape(text: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        return text.to_owned();
    }
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl AppView {
    pub(crate) fn notify_message(&self, notification: &Notification, cx: &mut Context<Self>) {
        // Den Raum, den man gerade liest, nicht zusätzlich melden.
        let visible = self.window_active
            && self.invite.is_none()
            && self.message_search.is_none()
            && !self.show_settings
            && self.room_settings.is_none()
            && self.open.active() == Some(notification.room_id.as_str());
        if !self.settings.notifications || visible {
            return;
        }
        let (title, body) = content(&self.settings, notification);
        // Der Aufruf kann blockieren, deshalb nicht im Oberflächen-Thread.
        cx.background_spawn(async move {
            let shown = notify_rust::Notification::new()
                .appname("Matrix")
                .summary(&title)
                .body(&escape(&body))
                .show();
            if let Err(error) = shown {
                eprintln!("Benachrichtigung nicht angezeigt: {error}");
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::{Notification, Settings, content};

    #[test]
    fn hidden_preview_reveals_nothing() {
        let notification = Notification {
            room_id: "!r".into(),
            room_name: "Geheim".into(),
            sender_name: "Anna".into(),
            body: "ä".repeat(500),
            is_mention: true,
        };
        let hidden = Settings {
            preview: false,
            ..Settings::default()
        };
        let (title, body) = content(&hidden, &notification);
        assert_eq!(
            (title.as_str(), body.as_str()),
            ("Matrix", "Neue Nachricht")
        );
        let (title, body) = content(&Settings::default(), &notification);
        assert_eq!(title, "Anna hat dich in Geheim erwähnt");
        assert_eq!(body.chars().count(), 201);
    }
}
