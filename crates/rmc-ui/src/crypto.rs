//! Geräteverifizierung und Schlüssel-Backup.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::Input,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, RecoveryState, VerificationState};

use crate::{
    app::AppView,
    theme::{TEXT_CAPTION, TEXT_LABEL},
    widgets::{dialog_actions, dialog_card, dialog_heading, icon_button},
};

#[derive(Default)]
pub(crate) struct CryptoState {
    pub device_verified: bool,
    pub recovery: Option<RecoveryState>,
    pub verification: Option<VerificationState>,
    /// Wird nur angezeigt, bis der Nutzer das Speichern bestätigt.
    pub recovery_key: Option<String>,
    pub entering_key: bool,
    pub banner_dismissed: bool,
}

/// Kleine Schaltfläche neben Erklärtexten.
fn compact(button: Button) -> Button {
    button.small().h(px(28.)).px_2()
}

impl AppView {
    fn command_button(
        &self,
        id: &'static str,
        label: &'static str,
        command: Command,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id)
            .label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                (this.send)(command.clone());
                cx.notify();
            }))
    }

    pub(crate) fn verify_button(&self, id: &'static str, cx: &mut Context<Self>) -> Button {
        compact(self.command_button(id, "Verifizieren", Command::RequestVerification, cx))
    }

    pub(crate) fn enable_backup_button(&self, id: &'static str, cx: &mut Context<Self>) -> Button {
        compact(self.command_button(id, "Einrichten", Command::EnableRecovery, cx))
    }

    pub(crate) fn enter_key_button(&self, id: &'static str, cx: &mut Context<Self>) -> Button {
        compact(Button::new(id))
            .label("Schlüssel eingeben")
            .on_click(cx.listener(|this, _, window, cx| {
                this.crypto.entering_key = true;
                this.recovery_input
                    .update(cx, |input, cx| input.focus(window, cx));
                cx.notify();
            }))
    }

    /// Hinweis unter der Raumliste, solange Verifizierung oder Backup fehlen.
    pub(crate) fn crypto_card(&self, compact: bool, cx: &mut Context<Self>) -> Option<Div> {
        let crypto = &self.crypto;
        let recovery = crypto.recovery?;
        let unverified = !crypto.device_verified && recovery != RecoveryState::Disabled;
        let no_backup = recovery == RecoveryState::Disabled;
        let incomplete = recovery == RecoveryState::Incomplete;
        if crypto.banner_dismissed || !(unverified || no_backup || incomplete) {
            return None;
        }

        let (title, text) = if no_backup {
            (
                "Backup einrichten",
                "Ohne Schlüssel-Backup gehen verschlüsselte Nachrichten beim Abmelden verloren.",
            )
        } else if unverified {
            (
                "Gerät verifizieren",
                "Erst dann kannst du ältere verschlüsselte Nachrichten lesen.",
            )
        } else {
            (
                "Backup verbinden",
                "Dieses Gerät braucht noch deinen Wiederherstellungsschlüssel.",
            )
        };
        if compact {
            // Die Einstellungen bieten dieselben Aktionen an.
            return Some(
                div().flex_none().p_3().child(
                    Button::new("crypto-settings")
                        .w_full()
                        .icon(Icon::new(IconName::ShieldAlert).text_color(cx.theme().warning))
                        .label(title)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.show_settings = true;
                            this.focus_dialog(window, cx);
                        })),
                ),
            );
        }
        let actions = div().flex().flex_wrap().gap_1p5().mt_1();
        let actions = if no_backup {
            actions.child(self.enable_backup_button("enable-backup", cx).primary())
        } else {
            actions
                .when(unverified, |row| {
                    row.child(self.verify_button("verify", cx).primary())
                })
                .child(self.enter_key_button("enter-key", cx))
        };
        let theme = cx.theme();
        Some(
            div()
                .flex_none()
                .relative()
                .m_3()
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Icon::new(IconName::ShieldAlert)
                                .with_size(px(16.))
                                .text_color(theme.warning),
                        )
                        .child(
                            div()
                                .text_size(TEXT_LABEL)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        ),
                )
                .child(
                    div()
                        .text_size(TEXT_CAPTION)
                        .line_height(px(17.))
                        .text_color(theme.muted_foreground)
                        .child(text),
                )
                .child(actions)
                .child(
                    div().absolute().top_2().right_2().child(
                        icon_button("dismiss-crypto", IconName::Close, "Ausblenden")
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.crypto.banner_dismissed = true;
                                cx.notify();
                            })),
                    ),
                ),
        )
    }

    /// Eingabe des Wiederherstellungsschlüssels.
    pub(crate) fn recovery_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.crypto.entering_key {
            return None;
        }
        Some(
            dialog_card(px(440.), cx)
                .p_6()
                .gap_4()
                .child(dialog_heading(
                    IconName::KeyRound,
                    "Schlüssel eingeben",
                    "Mit deinem Wiederherstellungsschlüssel oder deiner Passphrase bestätigst du \
                     dieses Gerät und kannst ältere Nachrichten lesen.",
                    cx,
                ))
                .child(Input::new(&self.recovery_input).large().mask_toggle())
                .child(
                    dialog_actions()
                        .child(Button::new("cancel-recover").label("Abbrechen").on_click(
                            cx.listener(|this, _, window, cx| this.dismiss_dialog(window, cx)),
                        ))
                        .child(
                            Button::new("recover")
                                .primary()
                                .label("Wiederherstellen")
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.recover(window, cx)),
                                ),
                        ),
                ),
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
        cx.notify();
    }

    /// Laufende Verifizierung oder neuer Wiederherstellungsschlüssel.
    pub(crate) fn crypto_dialog(&self, cx: &mut Context<Self>) -> Option<Div> {
        let card = dialog_card(px(460.), cx).p_6().gap_4();
        if let Some(key) = &self.crypto.recovery_key {
            Some(self.recovery_key_card(card, key.clone(), cx))
        } else {
            let state = self.crypto.verification.as_ref()?;
            Some(self.verification_card(card, state, cx))
        }
    }

    fn recovery_key_card(&self, card: Div, key: String, cx: &mut Context<Self>) -> Div {
        let copy = key.clone();
        let theme = cx.theme();
        card.child(dialog_heading(
            IconName::KeyRound,
            "Wiederherstellungsschlüssel",
            "Speichere ihn jetzt, etwa in deinem Passwortmanager. Er wird nur einmal angezeigt.",
            cx,
        ))
        .child(
            div()
                .p_4()
                .rounded(theme.radius)
                .bg(theme.muted)
                .font_family(theme.mono_font_family.clone())
                .text_size(TEXT_LABEL)
                .child(key),
        )
        .child(
            dialog_actions()
                .child(
                    Button::new("copy-key")
                        .icon(IconName::Copy)
                        .label("Kopieren")
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                        }),
                )
                .child(
                    Button::new("key-saved")
                        .primary()
                        .label("Ich habe ihn gespeichert")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.crypto.recovery_key = None;
                            cx.notify();
                        })),
                ),
        )
    }

    fn verification_card(
        &self,
        card: Div,
        state: &VerificationState,
        cx: &mut Context<Self>,
    ) -> Div {
        let close = |cx: &mut Context<Self>| {
            dialog_actions().child(
                Button::new("close-verification")
                    .primary()
                    .label("Fertig")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.crypto.verification = None;
                        cx.notify();
                    })),
            )
        };
        match state {
            VerificationState::Requested {
                user_id, incoming, ..
            } => card
                .child(dialog_heading(
                    IconName::MonitorSmartphone,
                    "Gerät verifizieren",
                    if *incoming {
                        format!("{user_id} bittet um Verifizierung.")
                    } else {
                        "Bestätige die Anfrage auf deinem anderen Gerät.".to_owned()
                    },
                    cx,
                ))
                .child(
                    dialog_actions()
                        .child(self.command_button(
                            "cancel",
                            "Abbrechen",
                            Command::CancelVerification,
                            cx,
                        ))
                        .when(*incoming, |row| {
                            row.child(
                                self.command_button(
                                    "accept",
                                    "Annehmen",
                                    Command::AcceptVerification,
                                    cx,
                                )
                                .primary(),
                            )
                        }),
                ),
            VerificationState::Emojis(emojis) => {
                let theme = cx.theme();
                let (fill, muted, radius) = (theme.muted, theme.muted_foreground, theme.radius);
                card.child(dialog_heading(
                    IconName::MonitorSmartphone,
                    "Symbole vergleichen",
                    "Zeigen beide Geräte dieselben Symbole in derselben Reihenfolge?",
                    cx,
                ))
                .child(div().flex().flex_wrap().justify_center().gap_2().children(
                    emojis.iter().map(|emoji| {
                        div()
                            .w(px(94.))
                            .py_3()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .rounded(radius)
                            .bg(fill)
                            .child(
                                div()
                                    .text_size(px(30.))
                                    .line_height(px(38.))
                                    .child(emoji.symbol.clone()),
                            )
                            .child(
                                div()
                                    .text_size(TEXT_CAPTION)
                                    .line_height(px(16.))
                                    .text_color(muted)
                                    .child(emoji.description.clone()),
                            )
                    }),
                ))
                .child(
                    dialog_actions()
                        .child(self.command_button(
                            "mismatch",
                            "Stimmen nicht überein",
                            Command::CancelVerification,
                            cx,
                        ))
                        .child(
                            self.command_button(
                                "match",
                                "Stimmen überein",
                                Command::ConfirmVerification,
                                cx,
                            )
                            .primary(),
                        ),
                )
            }
            VerificationState::Done => card
                .child(dialog_heading(
                    IconName::ShieldCheck,
                    "Gerät verifiziert",
                    "Du kannst jetzt sicher verschlüsselt schreiben.",
                    cx,
                ))
                .child(close(cx)),
            VerificationState::Cancelled { reason } => card
                .child(dialog_heading(
                    IconName::ShieldAlert,
                    "Verifizierung abgebrochen",
                    reason.clone(),
                    cx,
                ))
                .child(close(cx)),
        }
    }
}
