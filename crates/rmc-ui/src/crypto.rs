//! Geräteverifizierung und Schlüssel-Backup.

use gpui_kit::component::button::Button;
use gpui_kit::*;
use rmc_core::{Command, Emoji, RecoveryState, VerificationState};

use crate::{
    app::AppView,
    login::form_field,
    theme::{
        EMOJI_WEIGHT, Glyph, MONO_FONT, RADIUS, TEXT_CAPTION, TEXT_SMALL, TypeScale as _, colors,
    },
    widgets::{DIALOG_BUTTON, Look, dialog_actions, dialog_card, glyph, pill},
};

/// Dialog, der eine Einrichtung erklärt und anbietet.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CryptoPrompt {
    /// Dieses Gerät bestätigen.
    Device,
    /// Schlüssel-Backup einrichten.
    Backup,
}

#[derive(Default)]
pub(crate) struct CryptoState {
    pub device_verified: bool,
    pub recovery: Option<RecoveryState>,
    pub verification: Option<VerificationState>,
    /// Wird nur angezeigt, bis der Nutzer das Speichern bestätigt.
    pub recovery_key: Option<String>,
    pub key_copied: bool,
    pub prompt: Option<CryptoPrompt>,
    pub entering_key: bool,
    pub hint_dismissed: bool,
}

/// Der Kern liefert die englischen Bezeichnungen der Matrix-Spezifikation;
/// hier stehen ihre deutschen, damit beide Geräte dasselbe Wort zeigen können.
const EMOJI_NAMES: [(&str, &str); 64] = [
    ("Dog", "Hund"),
    ("Cat", "Katze"),
    ("Lion", "Löwe"),
    ("Horse", "Pferd"),
    ("Unicorn", "Einhorn"),
    ("Pig", "Schwein"),
    ("Elephant", "Elefant"),
    ("Rabbit", "Hase"),
    ("Panda", "Panda"),
    ("Rooster", "Hahn"),
    ("Penguin", "Pinguin"),
    ("Turtle", "Schildkröte"),
    ("Fish", "Fisch"),
    ("Octopus", "Oktopus"),
    ("Butterfly", "Schmetterling"),
    ("Flower", "Blume"),
    ("Tree", "Baum"),
    ("Cactus", "Kaktus"),
    ("Mushroom", "Pilz"),
    ("Globe", "Globus"),
    ("Moon", "Mond"),
    ("Cloud", "Wolke"),
    ("Fire", "Feuer"),
    ("Banana", "Banane"),
    ("Apple", "Apfel"),
    ("Strawberry", "Erdbeere"),
    ("Corn", "Mais"),
    ("Pizza", "Pizza"),
    ("Cake", "Kuchen"),
    ("Heart", "Herz"),
    ("Smiley", "Smiley"),
    ("Robot", "Roboter"),
    ("Hat", "Hut"),
    ("Glasses", "Brille"),
    ("Spanner", "Schraubenschlüssel"),
    ("Santa", "Weihnachtsmann"),
    ("Thumbs Up", "Daumen hoch"),
    ("Umbrella", "Regenschirm"),
    ("Hourglass", "Sanduhr"),
    ("Clock", "Wecker"),
    ("Gift", "Geschenk"),
    ("Light Bulb", "Glühbirne"),
    ("Book", "Buch"),
    ("Pencil", "Bleistift"),
    ("Paperclip", "Büroklammer"),
    ("Scissors", "Schere"),
    ("Lock", "Schloss"),
    ("Key", "Schlüssel"),
    ("Hammer", "Hammer"),
    ("Telephone", "Telefon"),
    ("Flag", "Flagge"),
    ("Train", "Zug"),
    ("Bicycle", "Fahrrad"),
    ("Aeroplane", "Flugzeug"),
    ("Rocket", "Rakete"),
    ("Trophy", "Pokal"),
    ("Ball", "Ball"),
    ("Guitar", "Gitarre"),
    ("Trumpet", "Trompete"),
    ("Bell", "Glocke"),
    ("Anchor", "Anker"),
    ("Headphones", "Kopfhörer"),
    ("Folder", "Ordner"),
    ("Pin", "Stecknadel"),
];

fn emoji_name(emoji: &Emoji) -> &str {
    EMOJI_NAMES
        .iter()
        .find(|(english, _)| english.eq_ignore_ascii_case(&emoji.description))
        .map_or(emoji.description.as_str(), |(_, german)| german)
}

impl AppView {
    /// Dialogknopf, der einen Befehl an den Kern schickt.
    fn command_button(
        &self,
        id: &'static str,
        label: &'static str,
        look: Look,
        command: Command,
        cx: &mut Context<Self>,
    ) -> Button {
        pill(id, label, look, DIALOG_BUTTON, cx).on_click(cx.listener(move |this, _, _, cx| {
            this.crypto.prompt = None;
            (this.send)(command.clone());
            cx.notify();
        }))
    }

    pub(crate) fn open_prompt(
        &mut self,
        prompt: CryptoPrompt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.crypto.prompt = Some(prompt);
        self.side_open = false;
        self.focus_view(window, cx);
    }

    pub(crate) fn enter_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.crypto.entering_key = true;
        self.side_open = false;
        self.recovery_input
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Zeile über der Raumliste, solange Verifizierung oder Backup fehlen.
    pub(crate) fn crypto_hint(&self, cx: &mut Context<Self>) -> Option<Div> {
        let recovery = self.crypto.recovery?;
        if self.crypto.hint_dismissed {
            return None;
        }
        // Ist nur das Backup gesperrt, hilft allein der Schlüssel.
        let (title, text, prompt) = if recovery == RecoveryState::Disabled {
            (
                "Schlüssel-Backup einrichten",
                "Schützt deine Nachrichten",
                Some(CryptoPrompt::Backup),
            )
        } else if !self.crypto.device_verified {
            (
                "Dieses Gerät bestätigen",
                "Ältere Nachrichten gesperrt",
                Some(CryptoPrompt::Device),
            )
        } else if recovery == RecoveryState::Incomplete {
            ("Schlüssel eingeben", "Ältere Nachrichten gesperrt", None)
        } else {
            return None;
        };
        let c = colors(cx);
        Some(
            div().px_2().child(
                div()
                    .id("crypto-hint")
                    .role(Role::Button)
                    .aria_label(title)
                    .min_h(px(56.))
                    .pl_2()
                    .pr_3()
                    .py_1p5()
                    .flex()
                    .items_center()
                    .gap_3()
                    .rounded(RADIUS)
                    .cursor_pointer()
                    .hover(move |row| row.bg(c.hover))
                    .child(
                        div()
                            .flex_none()
                            .w(px(44.))
                            .h(px(40.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(glyph(Glyph::Shield, px(24.))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .type_scale(TEXT_SMALL)
                                    .text_color(c.muted)
                                    .child(text),
                            ),
                    )
                    .child(glyph(Glyph::Chevron, px(16.)).text_color(c.muted))
                    .on_click(cx.listener(move |this, _, window, cx| match prompt {
                        Some(prompt) => this.open_prompt(prompt, window, cx),
                        None => this.enter_key(window, cx),
                    })),
            ),
        )
    }

    fn later_button(&self, cx: &mut Context<Self>) -> Button {
        pill("later", "Später", Look::Quiet, DIALOG_BUTTON, cx).on_click(cx.listener(
            |this, _, _, cx| {
                this.crypto.prompt = None;
                this.crypto.hint_dismissed = true;
                cx.notify();
            },
        ))
    }

    /// Erklärung vor der Bestätigung oder dem Einrichten des Backups.
    pub(crate) fn prompt_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        Some(match self.crypto.prompt? {
            CryptoPrompt::Device => dialog_card(
                "Dieses Gerät bestätigen",
                "Danach kannst du auch ältere verschlüsselte Nachrichten lesen.",
                cx,
            )
            .child(dialog_actions([
                self.command_button(
                    "verify",
                    "Mit anderem Gerät bestätigen",
                    Look::Primary,
                    Command::RequestVerification,
                    cx,
                ),
                pill(
                    "enter-key",
                    "Schlüssel eingeben",
                    Look::Edge,
                    DIALOG_BUTTON,
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.enter_key(window, cx))),
                self.later_button(cx),
            ])),
            CryptoPrompt::Backup => dialog_card(
                "Schlüssel-Backup einrichten",
                "Ohne Backup gehen verschlüsselte Nachrichten beim Abmelden verloren. \
                 Du bekommst einen Schlüssel, mit dem du sie wiederherstellst.",
                cx,
            )
            .child(dialog_actions([
                self.command_button(
                    "enable-backup",
                    "Einrichten",
                    Look::Primary,
                    Command::EnableRecovery,
                    cx,
                ),
                self.later_button(cx),
            ])),
        })
    }

    /// Eingabe des Wiederherstellungsschlüssels.
    pub(crate) fn recovery_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if !self.crypto.entering_key {
            return None;
        }
        let back = if self.crypto.prompt.is_some() {
            "Zurück"
        } else {
            "Abbrechen"
        };
        Some(
            dialog_card(
                "Schlüssel eingeben",
                "Du hast ihn beim Einrichten des Backups gespeichert, etwa in deinem \
                 Passwortmanager.",
                cx,
            )
            .child(form_field(
                "Schlüssel oder Passphrase",
                &self.recovery_input,
                true,
                false,
                false,
                window,
                cx,
            ))
            .child(dialog_actions([
                pill(
                    "recover",
                    "Wiederherstellen",
                    Look::Primary,
                    DIALOG_BUTTON,
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.recover(window, cx))),
                pill("cancel-recover", back, Look::Quiet, DIALOG_BUTTON, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_dialog(window, cx))),
            ])),
        )
    }

    pub(crate) fn recover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let secret = self.recovery_input.read(cx).value().trim().to_owned();
        if secret.is_empty() {
            return;
        }
        (self.send)(Command::Recover { secret });
        self.recovery_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.crypto.entering_key = false;
        self.crypto.prompt = None;
        cx.notify();
    }

    /// Laufende Verifizierung oder neuer Wiederherstellungsschlüssel.
    pub(crate) fn crypto_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        if let Some(key) = &self.crypto.recovery_key {
            Some(self.recovery_key_card(key, cx))
        } else {
            let state = self.crypto.verification.as_ref()?;
            Some(self.verification_card(state, cx))
        }
    }

    fn recovery_key_card(&self, key: &str, cx: &mut Context<Self>) -> Div {
        let copy = key.to_owned();
        let c = colors(cx);
        let label = if self.crypto.key_copied {
            "Kopiert"
        } else {
            "Kopieren"
        };
        dialog_card(
            "Speichere diesen Schlüssel",
            "Er wird nur jetzt angezeigt. Am besten legst du ihn in deinen Passwortmanager.",
            cx,
        )
        .child(
            div()
                .p_4()
                .flex()
                .items_center()
                .gap_2()
                .rounded(RADIUS)
                .bg(c.field)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(MONO_FONT)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .child(key.to_owned()),
                )
                .child(
                    pill("copy-key", label, Look::Quiet, px(32.), cx)
                        .px_3()
                        .bg(c.panel)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                            this.crypto.key_copied = true;
                            cx.notify();
                        })),
                ),
        )
        .child(dialog_actions([pill(
            "key-saved",
            "Ich habe ihn gespeichert",
            Look::Primary,
            DIALOG_BUTTON,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.crypto.recovery_key = None;
            this.crypto.key_copied = false;
            cx.notify();
        }))]))
    }

    fn verification_card(&self, state: &VerificationState, cx: &mut Context<Self>) -> Div {
        let close = |label: &'static str, look: Look, cx: &mut Context<Self>| {
            pill("close-verification", label, look, DIALOG_BUTTON, cx).on_click(cx.listener(
                |this, _, _, cx| {
                    this.crypto.verification = None;
                    cx.notify();
                },
            ))
        };
        match state {
            VerificationState::Requested {
                user_id,
                incoming: true,
                ..
            } => dialog_card(
                "Anderes Gerät bestätigen?",
                format!(
                    "{user_id} hat sich auf einem weiteren Gerät angemeldet und bittet um \
                     Bestätigung. Nimm nur an, wenn du das selbst warst."
                ),
                cx,
            )
            .child(dialog_actions([
                self.command_button(
                    "accept",
                    "Annehmen",
                    Look::Primary,
                    Command::AcceptVerification,
                    cx,
                ),
                self.command_button(
                    "decline",
                    "Ablehnen",
                    Look::Edge,
                    Command::CancelVerification,
                    cx,
                ),
            ])),
            VerificationState::Requested { .. } => dialog_card(
                "Weiter auf deinem anderen Gerät",
                "Öffne dort Matrix und nimm die Anfrage an. Hier geht es dann von selbst weiter.",
                cx,
            )
            .child(dialog_actions([self.command_button(
                "cancel",
                "Abbrechen",
                Look::Edge,
                Command::CancelVerification,
                cx,
            )])),
            VerificationState::Accepted => dialog_card(
                "Anfrage angenommen",
                "Starte den Emoji-Vergleich auf deinem anderen Gerät. Bietet es das nicht an, \
                 starte ihn hier.",
                cx,
            )
            .child(dialog_actions([
                self.command_button(
                    "compare",
                    "Vergleich hier starten",
                    Look::Primary,
                    Command::CompareEmojis,
                    cx,
                ),
                self.command_button(
                    "cancel",
                    "Abbrechen",
                    Look::Edge,
                    Command::CancelVerification,
                    cx,
                ),
            ])),
            VerificationState::Emojis(emojis) => dialog_card(
                "Siehst du dieselben Symbole?",
                "Vergleiche sie mit deinem anderen Gerät. Auch die Reihenfolge muss stimmen.",
                cx,
            )
            .child(self.emoji_grid(emojis, cx))
            .child(dialog_actions([
                self.command_button(
                    "match",
                    "Stimmen überein",
                    Look::Primary,
                    Command::ConfirmVerification,
                    cx,
                ),
                self.command_button(
                    "mismatch",
                    "Stimmen nicht überein",
                    Look::Warn,
                    Command::CancelVerification,
                    cx,
                ),
            ])),
            VerificationState::Done => dialog_card(
                "Gerät bestätigt",
                "Ältere verschlüsselte Nachrichten werden jetzt geladen.",
                cx,
            )
            .child(dialog_actions([close("Fertig", Look::Primary, cx)])),
            // War dieses Gerät schon bestätigt, ging es um ein anderes.
            VerificationState::Cancelled { .. } if self.crypto.device_verified => dialog_card(
                "Bestätigung abgebrochen",
                "Das andere Gerät ist weiterhin nicht bestätigt.",
                cx,
            )
            .child(dialog_actions([close("Schließen", Look::Primary, cx)])),
            VerificationState::Cancelled { .. } => dialog_card(
                "Bestätigung abgebrochen",
                "Dieses Gerät ist weiterhin nicht bestätigt. Du kannst es jederzeit neu versuchen.",
                cx,
            )
            .child(dialog_actions([
                pill("retry", "Neu versuchen", Look::Primary, DIALOG_BUTTON, cx).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.crypto.verification = None;
                        this.open_prompt(CryptoPrompt::Device, window, cx);
                    }),
                ),
                close("Schließen", Look::Quiet, cx),
            ])),
        }
    }

    fn emoji_grid(&self, emojis: &[Emoji], cx: &App) -> Div {
        let muted = colors(cx).muted;
        div()
            .py_1()
            .flex()
            .flex_wrap()
            .gap_y_4()
            .children(emojis.iter().map(|emoji| {
                div()
                    .w(relative(0.25))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(EMOJI_WEIGHT)
                            .text_size(px(36.))
                            .line_height(px(44.))
                            .child(emoji.symbol.clone()),
                    )
                    .child(
                        div()
                            .type_scale(TEXT_CAPTION)
                            .text_color(muted)
                            .text_center()
                            .child(emoji_name(emoji).to_owned()),
                    )
            }))
    }

    /// Rückfrage vor dem Abmelden; ohne Backup steht das Einrichten vorn.
    pub(crate) fn logout_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.confirm_logout {
            return None;
        }
        let no_backup = self.crypto.recovery == Some(RecoveryState::Disabled);
        let text = if no_backup {
            "Du hast kein Schlüssel-Backup. Verschlüsselte Nachrichten gehen beim Abmelden \
             verloren."
        } else {
            "Für verschlüsselte Nachrichten brauchst du beim nächsten Anmelden ein anderes Gerät \
             oder deinen Schlüssel."
        };
        let mut actions = Vec::new();
        if no_backup {
            actions.push(
                pill(
                    "backup-first",
                    "Zuerst Backup einrichten",
                    Look::Primary,
                    DIALOG_BUTTON,
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.confirm_logout = false;
                    this.open_prompt(CryptoPrompt::Backup, window, cx);
                })),
            );
        }
        let look = if no_backup { Look::Warn } else { Look::Danger };
        actions.push(
            pill("logout-confirm", "Abmelden", look, DIALOG_BUTTON, cx).on_click(cx.listener(
                |this, _, _, cx| {
                    this.confirm_logout = false;
                    (this.send)(Command::Logout);
                    cx.notify();
                },
            )),
        );
        actions.push(
            pill("logout-cancel", "Abbrechen", Look::Quiet, DIALOG_BUTTON, cx)
                .on_click(cx.listener(|this, _, window, cx| this.dismiss_dialog(window, cx))),
        );
        Some(dialog_card("Auf diesem Gerät abmelden?", text, cx).child(dialog_actions(actions)))
    }
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::{Emoji, emoji_name};

    #[test]
    fn emoji_names_are_translated_or_kept() {
        let emoji = |description: &str| Emoji {
            symbol: "x".into(),
            description: description.into(),
        };
        assert_eq!(emoji_name(&emoji("Thumbs up")), "Daumen hoch");
        assert_eq!(emoji_name(&emoji("Neues Symbol")), "Neues Symbol");
    }
}
