//! Einstellungen: Speicherung und Dialog.

use std::{fs, path::Path};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, Theme, ThemeMode,
    button::{Button, ButtonVariants as _},
    switch::Switch,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, RecoveryState, SessionState};

use crate::{
    app::AppView,
    format,
    theme::{TEXT_LABEL, TEXT_SMALL, TEXT_TITLE},
    widgets::{Shape, avatar, dialog_card, group_label, icon_button},
};

/// Einstellungen der Oberfläche, gespeichert als `name=wert` je Zeile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub dark: bool,
    pub notifications: bool,
    /// Absender und Text in Benachrichtigungen anzeigen.
    pub preview: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: true,
            notifications: true,
            preview: true,
        }
    }
}

impl Settings {
    /// Fehlt die Datei oder eine Zeile, gilt der Standardwert.
    pub fn load(path: &Path) -> Self {
        Self::parse(&fs::read_to_string(path).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let Ok(value) = value.trim().parse() else {
                continue;
            };
            match name.trim() {
                "dark" => settings.dark = value,
                "notifications" => settings.notifications = value,
                "preview" => settings.preview = value,
                _ => {}
            }
        }
        settings
    }

    fn serialize(self) -> String {
        format!(
            "dark={}\nnotifications={}\npreview={}\n",
            self.dark, self.notifications, self.preview
        )
    }

    pub fn save(self, path: &Path) -> std::io::Result<()> {
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        fs::write(path, self.serialize())
    }

    pub fn theme(self) -> ThemeMode {
        if self.dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        }
    }
}

impl AppView {
    /// Übernimmt geänderte Einstellungen und speichert sie.
    pub(crate) fn change_settings(
        &mut self,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if settings.dark != self.settings.dark {
            Theme::change(settings.theme(), Some(window), cx);
        }
        self.settings = settings;
        if let Some(path) = &self.settings_path
            && let Err(error) = settings.save(path)
        {
            self.error = Some(format!("Einstellungen nicht gespeichert: {error}").into());
        }
        cx.notify();
    }

    fn setting_switch(
        &self,
        id: &'static str,
        title: &'static str,
        text: &'static str,
        checked: bool,
        apply: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> Div {
        let view = cx.entity();
        let switch = Switch::new(id)
            .checked(checked)
            .accessibility_label(title)
            .on_click(move |value, window, cx| {
                view.update(cx, |this, cx| {
                    let mut settings = this.settings;
                    apply(&mut settings, *value);
                    this.change_settings(settings, window, cx);
                });
            });
        setting_row(title, text, cx).child(switch)
    }

    /// Auswahl zwischen hellem und dunklem Design.
    fn theme_choice(&self, cx: &mut Context<Self>) -> Div {
        let option = |label: &'static str, icon: IconName, dark: bool, cx: &mut Context<Self>| {
            let selected = self.settings.dark == dark;
            let theme = cx.theme();
            let hover = theme.accent;
            div()
                .id(label)
                .flex_1()
                .h(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .rounded(theme.radius)
                .border_1()
                .text_size(TEXT_LABEL)
                .cursor_pointer()
                .map(|card| {
                    if selected {
                        card.border_color(theme.primary)
                            .bg(theme.primary.opacity(0.12))
                            .font_weight(FontWeight::SEMIBOLD)
                    } else {
                        card.border_color(theme.border)
                            .hover(move |card| card.bg(hover))
                    }
                })
                .child(Icon::new(icon).with_size(px(16.)))
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let settings = Settings {
                        dark,
                        ..this.settings
                    };
                    this.change_settings(settings, window, cx);
                }))
        };
        div()
            .flex()
            .gap_2()
            .child(option("Hell", IconName::Sun, false, cx))
            .child(option("Dunkel", IconName::Moon, true, cx))
    }

    /// Verschlüsselungsstand; bleibt erreichbar, wenn der Hinweis ausgeblendet ist.
    fn security_settings(&self, cx: &mut Context<Self>) -> Div {
        let verified = self.crypto.device_verified;
        let (device, device_text) = if verified {
            ("Gerät verifiziert", "Andere vertrauen diesem Gerät.")
        } else {
            (
                "Gerät nicht verifiziert",
                "Bestätige es mit einem anderen Gerät oder deinem Schlüssel.",
            )
        };
        let (backup, backup_text) = match self.crypto.recovery {
            Some(RecoveryState::Enabled) => (
                "Schlüssel-Backup aktiv",
                "Alte Nachrichten bleiben nach dem Abmelden lesbar.",
            ),
            Some(RecoveryState::Disabled) => (
                "Kein Schlüssel-Backup",
                "Beim Abmelden gehen verschlüsselte Nachrichten verloren.",
            ),
            Some(RecoveryState::Incomplete) => (
                "Schlüssel-Backup nicht verbunden",
                "Dieses Gerät braucht noch deinen Wiederherstellungsschlüssel.",
            ),
            Some(RecoveryState::Unknown) | None => {
                ("Schlüssel-Backup", "Der Stand ist noch nicht bekannt.")
            }
        };
        let recovery = self.crypto.recovery;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(setting_row(device, device_text, cx).when(!verified, |row| {
                row.child(self.verify_button("settings-verify", cx))
            }))
            .child(
                setting_row(backup, backup_text, cx)
                    .when(recovery == Some(RecoveryState::Incomplete), |row| {
                        row.child(self.enter_key_button("settings-key", cx))
                    })
                    .when(recovery == Some(RecoveryState::Disabled), |row| {
                        row.child(self.enable_backup_button("settings-backup", cx))
                    }),
            )
    }

    fn logout_row(&self, cx: &mut Context<Self>) -> Div {
        if !self.confirm_logout {
            return div().flex().child(
                Button::new("logout")
                    .icon(IconName::LogOut)
                    .label("Abmelden")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_logout = true;
                        cx.notify();
                    })),
            );
        }
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(TEXT_LABEL)
                    .child("Wirklich abmelden?"),
            )
            .child(
                Button::new("logout-cancel")
                    .label("Abbrechen")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_logout = false;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("logout-confirm")
                    .danger()
                    .label("Abmelden")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_settings = false;
                        this.confirm_logout = false;
                        (this.send)(Command::Logout);
                        cx.notify();
                    })),
            )
    }

    pub(crate) fn settings_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.show_settings {
            return None;
        }
        let SessionState::LoggedIn { user_id } = &self.session else {
            return None;
        };
        let name = format::local_part(user_id);
        let border = cx.theme().border;
        let account = div()
            .flex()
            .items_center()
            .gap_3()
            .child(avatar(user_id, name, px(44.), Shape::Person, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.to_owned()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(TEXT_SMALL)
                            .text_color(cx.theme().muted_foreground)
                            .child(user_id.clone()),
                    ),
            );
        let section = |title: &'static str, content: Div, cx: &App| {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .pt_4()
                .border_t_1()
                .border_color(border)
                .child(group_label(title, cx))
                .child(content)
        };
        let notifications = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.setting_switch(
                "setting-notifications",
                "Desktop-Benachrichtigungen",
                "Bei neuen Nachrichten und Erwähnungen",
                self.settings.notifications,
                |s, value| s.notifications = value,
                cx,
            ))
            .child(self.setting_switch(
                "setting-preview",
                "Absender und Text anzeigen",
                "Sonst steht dort nur „Neue Nachricht“",
                self.settings.preview,
                |s, value| s.preview = value,
                cx,
            ));
        let theme_choice = self.theme_choice(cx);
        let security = self.security_settings(cx);
        let logout = self.logout_row(cx);

        Some(
            dialog_card(px(500.), cx)
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pl_6()
                        .pr_4()
                        .pt_4()
                        .pb_3()
                        .child(
                            div()
                                .text_size(TEXT_TITLE)
                                .font_weight(FontWeight::BOLD)
                                .child("Einstellungen"),
                        )
                        .child(
                            icon_button("close-settings", IconName::Close, "Schließen (Esc)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.dismiss_dialog(window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .id("settings-body")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .px_6()
                        .pb_6()
                        .child(account)
                        .child(section("Darstellung", theme_choice, cx))
                        .child(section("Benachrichtigungen", notifications, cx))
                        .child(section("Sicherheit", security, cx))
                        .child(section("Sitzung", logout, cx)),
                ),
        )
    }
}

/// Zeile mit Titel und Erklärung; das Bedienelement folgt als Kind rechts.
fn setting_row(title: &'static str, text: &'static str, cx: &App) -> Div {
    div().flex().items_center().gap_4().child(
        div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(TEXT_LABEL)
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .child(
                div()
                    .text_size(TEXT_SMALL)
                    .line_height(px(18.))
                    .text_color(cx.theme().muted_foreground)
                    .child(text),
            ),
    )
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::Settings;

    #[test]
    fn unknown_or_broken_lines_keep_defaults() {
        let parsed = Settings::parse("dark=false\nnotifications=vielleicht\nx=true\n");
        assert_eq!(
            parsed,
            Settings {
                dark: false,
                ..Settings::default()
            }
        );
        assert_eq!(Settings::parse(&parsed.serialize()), parsed);
    }
}
