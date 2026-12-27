//! Einstellungen: Speicherung und Dialog.

use std::{fs, path::Path};

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, Theme, ThemeMode,
    button::{Button, ButtonVariants as _},
    switch::Switch,
};
use gpui_kit::*;
use rmc_core::{Command, SessionState};

use crate::app::AppView;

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
        label: &'static str,
        checked: bool,
        apply: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> Switch {
        let view = cx.entity();
        Switch::new(id)
            .checked(checked)
            .label(label)
            .on_click(move |value, window, cx| {
                view.update(cx, |this, cx| {
                    let mut settings = this.settings;
                    apply(&mut settings, *value);
                    this.change_settings(settings, window, cx);
                });
            })
    }

    pub(crate) fn settings_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.show_settings {
            return None;
        }
        let SessionState::LoggedIn { user_id } = &self.session else {
            return None;
        };
        let muted = cx.theme().muted_foreground;
        let section = |title: &'static str| div().text_sm().text_color(muted).child(title);

        let card =
            div()
                .w(px(420.))
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded_lg()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Einstellungen"),
                )
                .child(section("Darstellung"))
                .child(self.setting_switch(
                    "setting-dark",
                    "Dunkles Design",
                    self.settings.dark,
                    |s, value| s.dark = value,
                    cx,
                ))
                .child(section("Benachrichtigungen"))
                .child(self.setting_switch(
                    "setting-notifications",
                    "Desktop-Benachrichtigungen",
                    self.settings.notifications,
                    |s, value| s.notifications = value,
                    cx,
                ))
                .child(self.setting_switch(
                    "setting-preview",
                    "Absender und Text anzeigen",
                    self.settings.preview,
                    |s, value| s.preview = value,
                    cx,
                ))
                .child(section("Konto"))
                .child(div().child(user_id.clone()))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(Button::new("logout").small().label("Abmelden").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.show_settings = false;
                                (this.send)(Command::Logout);
                                cx.notify();
                            }),
                        ))
                        .child(
                            Button::new("close-settings")
                                .primary()
                                .small()
                                .label("Fertig")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_settings = false;
                                    cx.notify();
                                })),
                        ),
                );

        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(black().opacity(0.5))
                .child(card),
        )
    }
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
