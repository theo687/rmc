//! Updater in der Oberfläche: Meldung und Abschnitt in den Einstellungen.

use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, Update, UpdateState};

use crate::{
    app::AppView,
    settings::{section, setting_row, switch_row},
    theme::{Glyph, RADIUS, TEXT_SMALL, TypeScale as _, colors},
    widgets::{Look, icon_button, pill},
};

#[derive(Default)]
pub(crate) struct Updater {
    /// Letzte Antwort des Kerns.
    state: Option<UpdateState>,
    checking: bool,
    downloading: bool,
    /// Die Meldung wurde weggeklickt.
    dismissed: bool,
}

impl Updater {
    /// Das gefundene Release, auch während oder nach einem Fehler beim Laden.
    fn found(&self) -> Option<&Update> {
        match self.state.as_ref()? {
            UpdateState::Available(update)
            | UpdateState::Ready { update, .. }
            | UpdateState::DownloadFailed { update, .. } => Some(update),
            UpdateState::UpToDate | UpdateState::CheckFailed(_) => None,
        }
    }
}

/// Ob die App das Release selbst einspielen kann.
fn installable(update: &Update) -> bool {
    update.installer.is_some() && rmc_core::can_self_update()
}

fn title(update: &Update) -> String {
    let kind = if update.prerelease {
        "Vorabversion"
    } else {
        "Version"
    };
    format!("{kind} {} ist verfügbar", update.version)
}

impl AppView {
    /// Die Demo ohne Einstellungen fragt nicht von selbst.
    pub(crate) fn check_for_update_on_start(&mut self, cx: &mut Context<Self>) {
        if self.settings_path.is_some() && self.settings.check_updates {
            self.check_for_update(cx);
        }
    }

    pub(crate) fn check_for_update(&mut self, cx: &mut Context<Self>) {
        // Ein laufender Download wird nicht abgebrochen.
        if self.updater.downloading {
            return;
        }
        self.updater = Updater {
            checking: true,
            ..Updater::default()
        };
        (self.send)(Command::CheckUpdate {
            prereleases: self.settings.prereleases,
        });
        cx.notify();
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        let Some(update) = self.updater.found().cloned() else {
            return;
        };
        if !installable(&update) {
            cx.open_url(&update.page);
        } else if !self.updater.downloading {
            self.updater.downloading = true;
            (self.send)(Command::DownloadUpdate(update));
        }
        cx.notify();
    }

    pub(crate) fn update_event(&mut self, state: UpdateState, cx: &mut Context<Self>) {
        self.updater.checking = false;
        self.updater.downloading = false;
        match &state {
            UpdateState::Ready { installer, .. } => {
                match rmc_core::launch_installer(installer) {
                    // Der Installer ersetzt die .exe und startet die App neu.
                    Ok(()) => cx.quit(),
                    Err(error) => {
                        self.error = Some(format!("Installer nicht gestartet: {error}").into());
                    }
                }
            }
            UpdateState::DownloadFailed { error, .. } => {
                self.error = Some(format!("Update nicht geladen: {error}").into());
            }
            _ => {}
        }
        self.updater.state = Some(state);
    }

    fn install_button(&self, id: &'static str, update: &Update, cx: &mut Context<Self>) -> Div {
        let label = match (installable(update), self.updater.downloading) {
            (false, _) => "Herunterladen",
            (true, false) => "Installieren",
            (true, true) => "Wird geladen…",
        };
        div().flex_none().child(
            pill(id, label, Look::Primary, px(36.), cx)
                .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
        )
    }

    /// Hinweis über der Ansicht, auch auf der Anmeldemaske.
    pub(crate) fn update_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let update = self.updater.found()?.clone();
        // In den Einstellungen steht dasselbe schon im Abschnitt.
        if self.updater.dismissed || self.show_settings {
            return None;
        }
        let c = colors(cx);
        Some(
            div()
                .max_w_full()
                .flex()
                .items_center()
                .gap_3()
                .pl_4()
                .pr_1()
                .py_1()
                .rounded(RADIUS)
                .border_1()
                .border_color(c.line)
                .bg(c.panel)
                .shadow(c.pop())
                .occlude()
                .type_scale(TEXT_SMALL)
                .child(div().min_w_0().child(title(&update)))
                .child(self.install_button("banner-update", &update, cx))
                .child(
                    icon_button("dismiss-update", Glyph::Close, px(36.), "Später", cx).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.updater.dismissed = true;
                            cx.notify();
                        }),
                    ),
                ),
        )
    }

    pub(crate) fn update_section(&self, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        let updater = &self.updater;
        let status: SharedString = match &updater.state {
            _ if updater.checking => "Suche läuft…".into(),
            None => "Noch nicht geprüft".into(),
            Some(UpdateState::UpToDate) => "Du hast die neueste Version".into(),
            Some(UpdateState::CheckFailed(error)) => {
                format!("Suche fehlgeschlagen: {error}").into()
            }
            Some(_) => updater.found().map(title).unwrap_or_default().into(),
        };
        let version = format!("Installiert: {}", rmc_core::current_version());
        let search = setting_row("Version", version, &c).child(
            pill(
                "check-update",
                "Nach Updates suchen",
                Look::Edge,
                px(36.),
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.check_for_update(cx))),
        );
        let found = updater.found().cloned();
        let result = setting_row("Stand", status, &c).when_some(found, |row, update| {
            row.child(self.install_button("settings-update", &update, cx))
        });
        let automatic = switch_row(
            "setting-check-updates",
            "Beim Start nach Updates suchen",
            "Fragt die Releases auf GitHub ab",
            self.settings.check_updates,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            let mut settings = this.settings.clone();
            settings.check_updates = !settings.check_updates;
            this.change_settings(settings, cx);
        }));
        let prereleases = switch_row(
            "setting-prereleases",
            "Vorabversionen erhalten",
            "Neuer, aber weniger erprobt",
            self.settings.prereleases,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            let mut settings = this.settings.clone();
            settings.prereleases = !settings.prereleases;
            this.change_settings(settings, cx);
        }));
        section("Updates", &c)
            .child(search)
            .child(result)
            .child(automatic)
            .child(prereleases)
    }
}
