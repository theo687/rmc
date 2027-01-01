//! Einstellungen: Speicherung und Ansicht im Hauptbereich.

use std::{fs, path::Path, path::PathBuf};

use gpui_kit::component::{
    Disableable as _,
    button::Button,
    input::{InputEvent, InputState},
    scroll::ScrollableElement as _,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::{Command, ProfileChange, RecoveryState, SessionState, SyncState};

use crate::{
    app::AppView,
    background::{self, Background, PATTERNS, SOLIDS},
    crypto::CryptoPrompt,
    format,
    login::form_field,
    room_settings::refreshed,
    theme::{
        self, Colors, Glyph, HEADER_HEIGHT, RADIUS, TEXT_CAPTION, TEXT_HEAD, TEXT_SMALL,
        TypeScale as _, colors,
    },
    themes::{self, THEMES, ThemeDef},
    widgets::{Look, Shape, edge_fade, glyph, hairline, icon_button, pill},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Appearance {
    Light,
    Dark,
    System,
}

impl Appearance {
    const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    fn label(self) -> &'static str {
        match self {
            Self::Light => "Hell",
            Self::Dark => "Dunkel",
            Self::System => "System",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Light => "hell",
            Self::Dark => "dunkel",
            Self::System => "system",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.id() == text)
    }
}

/// Einstellungen der Oberfläche, gespeichert als `name=wert` je Zeile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Settings {
    pub appearance: Appearance,
    /// `ThemeDef::id` des Farbschemas.
    pub theme: &'static str,
    pub background: Background,
    /// Zuletzt gewählte Bilddatei; bleibt erhalten, wenn etwas anderes gewählt ist.
    pub background_image: Option<PathBuf>,
    pub notifications: bool,
    /// Absender und Text in Benachrichtigungen anzeigen.
    pub preview: bool,
    /// Beim Start nach einer neuen Version suchen.
    pub check_updates: bool,
    /// Auch Vorabversionen anbieten.
    pub prereleases: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            theme: THEMES[0].id,
            background: Background::Plain,
            background_image: None,
            notifications: true,
            preview: true,
            check_updates: true,
            prereleases: false,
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
        let mut appearance = None;
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let trimmed = value.trim();
            let flag = trimmed.parse::<bool>().ok();
            match name.trim() {
                "appearance" => appearance = Appearance::parse(trimmed).or(appearance),
                // Ältere Dateien kennen nur hell und dunkel.
                "dark" => {
                    if let Some(dark) = flag {
                        settings.appearance = if dark {
                            Appearance::Dark
                        } else {
                            Appearance::Light
                        };
                    }
                }
                "theme" => settings.theme = themes::find(trimmed).id,
                "background" => {
                    settings.background = Background::parse(trimmed).unwrap_or(settings.background);
                }
                // Dateinamen dürfen am Rand Leerzeichen haben.
                "background_image" if !value.is_empty() => {
                    settings.background_image = Some(value.into());
                }
                "notifications" => settings.notifications = flag.unwrap_or(settings.notifications),
                "preview" => settings.preview = flag.unwrap_or(settings.preview),
                "check_updates" => {
                    settings.check_updates = flag.unwrap_or(settings.check_updates);
                }
                "prereleases" => settings.prereleases = flag.unwrap_or(settings.prereleases),
                _ => {}
            }
        }
        if let Some(appearance) = appearance {
            settings.appearance = appearance;
        }
        settings
    }

    fn serialize(&self) -> String {
        let mut text = format!(
            "appearance={}\ntheme={}\nbackground={}\nnotifications={}\npreview={}\n\
             check_updates={}\nprereleases={}\n",
            self.appearance.id(),
            self.theme,
            self.background.serialize(),
            self.notifications,
            self.preview,
            self.check_updates,
            self.prereleases
        );
        // Ein Pfad mit Zeilenumbruch könnte sonst weitere Zeilen einschleusen.
        if let Some(path) = self.background_image.as_deref().and_then(Path::to_str)
            && !path.contains(['\n', '\r'])
        {
            text.push_str(&format!("background_image={path}\n"));
        }
        text
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        fs::write(path, self.serialize())
    }

    pub fn is_dark(&self, system: WindowAppearance) -> bool {
        match self.appearance {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::System => matches!(
                system,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        }
    }
}

/// Feld für den Anzeigenamen und laufende Änderungen am eigenen Profil.
pub(crate) struct ProfileEdit {
    name: Entity<InputState>,
    /// Zuletzt vom Server übernommener Name.
    saved: String,
    busy: Vec<ProfileChange>,
    /// Ein neuer Stand wartet darauf, ins Feld übernommen zu werden.
    pub stale: bool,
    _subscription: Subscription,
}

impl AppView {
    /// Übernimmt geänderte Einstellungen sofort und speichert sie.
    pub(crate) fn change_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.settings, settings);
        let system = self.system_appearance;
        if (old.theme, old.is_dark(system)) != (self.settings.theme, self.settings.is_dark(system))
        {
            theme::apply(self.settings.theme, self.settings.is_dark(system), cx);
        }
        if (old.background, &old.background_image)
            != (self.settings.background, &self.settings.background_image)
        {
            self.reload_backdrop(cx);
        }
        if let Some(path) = &self.settings_path
            && let Err(error) = self.settings.save(path)
        {
            self.error = Some(format!("Einstellungen nicht gespeichert: {error}").into());
        }
        // Der andere Kanal kann etwas anderes anbieten.
        if old.prereleases != self.settings.prereleases {
            self.check_for_update(cx);
        }
        cx.notify();
    }

    fn edit_settings(&mut self, edit: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let mut settings = self.settings.clone();
        edit(&mut settings);
        self.change_settings(settings, cx);
    }

    /// Das Betriebssystem hat zwischen hell und dunkel gewechselt.
    pub(crate) fn system_appearance_changed(
        &mut self,
        appearance: WindowAppearance,
        cx: &mut Context<Self>,
    ) {
        let before = self.settings.is_dark(self.system_appearance);
        self.system_appearance = appearance;
        let dark = self.settings.is_dark(appearance);
        if dark != before {
            theme::apply(self.settings.theme, dark, cx);
            cx.notify();
        }
    }

    pub(crate) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_settings = true;
        self.close_room_settings();
        self.side_open = false;
        self.room_menu = false;
        let saved = self.profile.0.clone().unwrap_or_default();
        let name = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder("Wie andere dich sehen");
            input.set_value(saved.clone(), window, cx);
            input
        });
        let subscription = cx.subscribe_in(&name, window, |this, _, event, _, cx| match event {
            InputEvent::PressEnter { .. } => this.save_display_name(cx),
            _ => cx.notify(),
        });
        // Eine noch laufende Änderung bleibt als solche sichtbar.
        let busy = self.profile_edit.take().map(|edit| edit.busy);
        self.profile_edit = Some(ProfileEdit {
            name,
            saved,
            busy: busy.unwrap_or_default(),
            stale: false,
            _subscription: subscription,
        });
        // Damit Esc in der Ansicht ankommt.
        self.focus_view(window, cx);
    }

    /// Übernimmt den Namen vom Server, ohne Getipptes zu überschreiben.
    pub(crate) fn refresh_profile_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let server = self.profile.0.clone().unwrap_or_default();
        let Some(edit) = &mut self.profile_edit else {
            return;
        };
        if !std::mem::take(&mut edit.stale) {
            return;
        }
        if let Some(value) = refreshed(&edit.name.read(cx).value(), &edit.saved, &server) {
            edit.name
                .update(cx, |input, cx| input.set_value(value, window, cx));
        }
        edit.saved = server;
    }

    /// Schickt eine Änderung ab, sofern keine derselben Art läuft.
    fn change_profile(&mut self, change: ProfileChange, cx: &mut Context<Self>) {
        if let Some(edit) = &mut self.profile_edit
            && !edit.busy.iter().any(|busy| same_kind(busy, &change))
        {
            edit.busy.push(change.clone());
            self.error = None;
            (self.send)(Command::ChangeProfile { change });
        }
        cx.notify();
    }

    /// Der eingetippte Name, sofern er sich speichern lässt.
    fn edited_name(&self, cx: &App) -> Option<String> {
        let edit = self.profile_edit.as_ref()?;
        let value = edit.name.read(cx).value();
        let value = value.trim();
        (!value.is_empty() && value != edit.saved).then(|| value.to_owned())
    }

    fn save_display_name(&mut self, cx: &mut Context<Self>) {
        if let Some(name) = self.edited_name(cx) {
            self.change_profile(ProfileChange::Name(name), cx);
        }
    }

    pub(crate) fn profile_change_finished(
        &mut self,
        change: ProfileChange,
        error: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if let Some(edit) = &mut self.profile_edit {
            edit.busy.retain(|busy| !same_kind(busy, &change));
        }
        match error {
            Some(error) => self.error = Some(format!("Profil nicht geändert: {error}").into()),
            None => {
                let notice = match change {
                    ProfileChange::Name(_) => "Anzeigename gespeichert",
                    ProfileChange::Avatar(Some(_)) => "Profilbild geändert",
                    ProfileChange::Avatar(None) => "Profilbild entfernt",
                };
                self.show_notice(notice.into(), cx);
            }
        }
    }

    fn pick_profile_avatar(&mut self, cx: &mut Context<Self>) {
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Auswählen".into()),
        });
        cx.spawn(async move |view, cx| {
            let result = choice.await;
            let _ = view.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.change_profile(ProfileChange::Avatar(Some(path)), cx);
                    }
                }
                Ok(Err(error)) => {
                    this.error = Some(format!("Dateidialog: {error}").into());
                    cx.notify();
                }
                // Abgebrochen.
                _ => {}
            });
        })
        .detach();
    }

    /// Profilbild und Anzeigename.
    fn account_profile(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let edit = self.profile_edit.as_ref()?;
        let c = colors(cx);
        let busy_avatar = edit
            .busy
            .iter()
            .any(|change| matches!(change, ProfileChange::Avatar(_)));
        let saving = edit
            .busy
            .iter()
            .any(|change| matches!(change, ProfileChange::Name(_)));
        let has_avatar = self.profile.1.is_some();
        let text = match (busy_avatar, has_avatar) {
            (true, _) => "Wird geändert…",
            (false, true) => "Sehen alle, mit denen du schreibst",
            (false, false) => "Noch keines gewählt",
        };
        let label = if has_avatar { "Ändern" } else { "Auswählen" };
        let avatar = setting_row("Profilbild", text, &c)
            .children(has_avatar.then(|| {
                pill("remove-avatar", "Entfernen", Look::Quiet, px(36.), cx)
                    .disabled(busy_avatar)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change_profile(ProfileChange::Avatar(None), cx);
                    }))
            }))
            .child(
                pill("pick-avatar", label, Look::Edge, px(36.), cx)
                    .disabled(busy_avatar)
                    .on_click(cx.listener(|this, _, _, cx| this.pick_profile_avatar(cx))),
            );
        let name = form_field("Anzeigename", &edit.name, false, saving, false, window, cx);
        let save = (saving || self.edited_name(cx).is_some()).then(|| {
            let label = if saving {
                "Wird gespeichert…"
            } else {
                "Speichern"
            };
            div().flex().child(
                pill("save-name", label, Look::Primary, px(40.), cx)
                    .disabled(saving)
                    .on_click(cx.listener(|this, _, _, cx| this.save_display_name(cx))),
            )
        });
        Some(
            section("Profil", &c)
                .child(avatar)
                .child(name.mt_4())
                .children(save.map(|save| save.mt_4())),
        )
    }

    fn setting_switch(
        &self,
        id: &'static str,
        title: &'static str,
        text: &'static str,
        checked: bool,
        flip: fn(&mut Settings),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        switch_row(id, title, text, checked, cx)
            .on_click(cx.listener(move |this, _, _, cx| this.edit_settings(flip, cx)))
    }

    fn appearance_row(&self, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        div()
            .flex()
            .items_center()
            .gap_4()
            .child(div().flex_1().min_w_0().child("Darstellung"))
            .child(
                div()
                    .flex()
                    .p(px(3.))
                    .rounded(px(20.))
                    .bg(c.active)
                    .children(Appearance::ALL.map(|choice| {
                        let selected = self.settings.appearance == choice;
                        div()
                            .id(choice.id())
                            .role(Role::RadioButton)
                            .aria_label(choice.label())
                            .aria_selected(selected)
                            .tab_index(0)
                            .h(px(34.))
                            .px(px(18.))
                            .flex()
                            .items_center()
                            .rounded(px(17.))
                            .border_1()
                            .border_color(transparent_black())
                            .focus_visible(|choice| choice.border_color(c.text))
                            .type_scale(TEXT_SMALL)
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .map(|choice| {
                                if selected {
                                    choice.bg(c.panel).text_color(c.text)
                                } else {
                                    choice.text_color(c.muted)
                                }
                            })
                            .child(choice.label())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.edit_settings(|s| s.appearance = choice, cx);
                            }))
                    })),
            )
    }

    fn theme_tiles(&self, cx: &mut Context<Self>) -> Div {
        let dark = colors(cx).dark;
        tile_grid().children(THEMES.iter().map(|theme| {
            let selected = self.settings.theme == theme.id;
            tile(
                ElementId::Name(format!("theme-{}", theme.id).into()),
                theme.name,
                selected,
                theme_sample(theme, dark),
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit_settings(|s| s.theme = theme.id, cx);
            }))
        }))
    }

    fn background_tiles(&self, cx: &mut Context<Self>) -> Div {
        let mut choices = vec![(Background::Plain, "Standard")];
        choices.extend(SOLIDS.iter().map(|s| (Background::Solid(s.id), s.name)));
        choices.extend(PATTERNS.iter().map(|p| (Background::Pattern(p.id), p.name)));
        let mut grid = tile_grid();
        for (choice, name) in choices {
            grid = grid.child(
                tile(
                    ElementId::Name(format!("background-{}", choice.serialize()).into()),
                    name,
                    self.settings.background == choice,
                    background::preview(choice, None, cx),
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_settings(|s| s.background = choice, cx);
                })),
            );
        }
        let image = self.backdrop.image.clone();
        let empty = image.is_none();
        let sample = background::preview(Background::Image, image, cx).when(empty, |sample| {
            sample
                .flex()
                .items_center()
                .justify_center()
                .text_color(colors(cx).muted)
                .child(glyph(Glyph::Image, px(20.)))
        });
        grid.child(
            tile(
                "background-image",
                "Eigenes Bild",
                self.settings.background == Background::Image,
                sample,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                // Erst das zuletzt genutzte Bild, ein weiterer Klick wählt ein neues.
                if this.settings.background != Background::Image
                    && this.settings.background_image.is_some()
                {
                    this.edit_settings(|s| s.background = Background::Image, cx);
                } else {
                    this.pick_backdrop(cx);
                }
            })),
        )
    }

    /// Datei und Fehler des eigenen Bildes.
    fn background_status(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.settings.background != Background::Image {
            return None;
        }
        let c = colors(cx);
        let name = self
            .settings
            .background_image
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (text, color) = match &self.backdrop.error {
            Some(error) => (format!("{error} Bis dahin gilt der Standard."), c.danger),
            None => (name, c.muted),
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .type_scale(TEXT_SMALL)
                        .text_color(color)
                        .child(text),
                )
                .child(
                    pill("pick-background", "Anderes Bild", Look::Edge, px(36.), cx)
                        .on_click(cx.listener(|this, _, _, cx| this.pick_backdrop(cx))),
                ),
        )
    }

    /// Verschlüsselungsstand; bleibt erreichbar, wenn der Hinweis ausgeblendet ist.
    fn security_rows(&self, cx: &mut Context<Self>) -> [Div; 2] {
        let c = colors(cx);
        let verified = self.crypto.device_verified;
        let known = self.crypto.recovery.is_some();
        let device = match (verified, known) {
            (true, _) => "Bestätigt",
            (false, true) => "Noch nicht bestätigt",
            (false, false) => "Der Stand ist noch nicht bekannt",
        };
        let action = |id: &'static str, label: &'static str, cx: &mut Context<Self>| -> Button {
            pill(id, label, Look::Primary, px(36.), cx)
        };
        let device_action =
            (!verified && known).then(|| {
                action("settings-verify", "Bestätigen", cx).on_click(cx.listener(
                    |this, _, window, cx| this.open_prompt(CryptoPrompt::Device, window, cx),
                ))
            });
        let (backup, backup_action) = match self.crypto.recovery {
            Some(RecoveryState::Enabled) => ("Eingerichtet", None),
            Some(RecoveryState::Disabled) => (
                "Nicht eingerichtet",
                Some(
                    action("settings-backup", "Einrichten", cx).on_click(cx.listener(
                        |this, _, window, cx| this.open_prompt(CryptoPrompt::Backup, window, cx),
                    )),
                ),
            ),
            Some(RecoveryState::Incomplete) => (
                "Auf diesem Gerät noch gesperrt",
                // Sonst führt schon die Zeile darüber dorthin.
                verified.then(|| {
                    action("settings-key", "Schlüssel eingeben", cx)
                        .on_click(cx.listener(|this, _, window, cx| this.enter_key(window, cx)))
                }),
            ),
            Some(RecoveryState::Unknown) | None => ("Der Stand ist noch nicht bekannt", None),
        };
        [
            setting_row("Dieses Gerät", device, &c).children(device_action),
            setting_row("Schlüssel-Backup", backup, &c).children(backup_action),
        ]
    }

    pub(crate) fn render_settings(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        let user_id = match &self.session {
            SessionState::LoggedIn { user_id } => user_id.as_str(),
            _ => "",
        };
        let connection = match self.sync {
            SyncState::Running => "Verbunden",
            SyncState::Idle => "Verbindung wird aufgebaut",
            SyncState::Offline => "Offline",
            SyncState::Error => "Synchronisation gestört",
        };
        // Mit Anzeigenamen stünde die Nutzer-ID sonst nirgends.
        let connection = match &self.profile.0 {
            Some(_) => format!("{user_id} · {connection}"),
            None => connection.to_owned(),
        };
        let account = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .child(
                self.face(
                    self.profile.1.as_deref(),
                    user_id,
                    self.profile
                        .0
                        .as_deref()
                        .unwrap_or_else(|| format::local_part(user_id)),
                    px(56.),
                    Shape::Person,
                    cx,
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .type_scale(TEXT_HEAD)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.profile.0.clone().unwrap_or_else(|| user_id.to_owned())),
                    )
                    .child(
                        div()
                            .truncate()
                            .type_scale(TEXT_SMALL)
                            .text_color(c.muted)
                            .child(connection),
                    ),
            )
            .child(
                pill("logout", "Abmelden", Look::Warn, px(40.), cx).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.confirm_logout = true;
                        this.focus_view(window, cx);
                    },
                )),
            );
        let security = section("Sicherheit", &c).children(self.security_rows(cx));
        let notifications = section("Benachrichtigungen", &c)
            .child(self.setting_switch(
                "setting-notifications",
                "Desktop-Benachrichtigungen",
                "Meldet neue Nachrichten in anderen Räumen",
                self.settings.notifications,
                |s| s.notifications = !s.notifications,
                cx,
            ))
            .child(self.setting_switch(
                "setting-preview",
                "Absender und Text anzeigen",
                "Sonst steht dort nur „Neue Nachricht“",
                self.settings.preview,
                |s| s.preview = !s.preview,
                cx,
            ));
        let updates = self.update_section(cx);
        let looks = div()
            .flex()
            .flex_col()
            .gap_6()
            .child(self.appearance_row(cx))
            .child(section("Farben", &c).gap_2().child(self.theme_tiles(cx)))
            .child(
                section("Chathintergrund", &c)
                    .gap_2()
                    .child(self.background_tiles(cx))
                    .children(self.background_status(cx)),
            );

        let close = icon_button(
            "close-settings",
            Glyph::Close,
            px(44.),
            "Einstellungen schließen (Esc)",
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.show_settings = false;
            cx.notify();
        }));
        let profile = self.account_profile(window, cx);
        settings_page(
            "Einstellungen",
            close,
            std::iter::once(account).chain(profile).chain([
                security,
                notifications,
                updates,
                looks,
            ]),
            cx,
        )
    }
}

/// Zwei Änderungen am selben Teil des Profils.
fn same_kind(a: &ProfileChange, b: &ProfileChange) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// Seite im Hauptbereich: Kopfzeile, darunter die Abschnitte in einer Spalte.
pub(crate) fn settings_page(
    title: &'static str,
    close: Button,
    sections: impl IntoIterator<Item = Div>,
    cx: &App,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .h(HEADER_HEIGHT)
                .pl_5()
                .pr_3()
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .type_scale(TEXT_HEAD)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(close),
        )
        .child(hairline(cx))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(
                    div().size_full().overflow_y_scrollbar().child(
                        div().w_full().flex().justify_center().child(
                            div()
                                .w_full()
                                .max_w(px(560.))
                                .px_5()
                                .pt_7()
                                .pb_10()
                                .flex()
                                .flex_col()
                                .gap_8()
                                .children(sections),
                        ),
                    ),
                )
                .child(edge_fade(colors(cx).chat, px(14.), true)),
        )
}

/// Abschnitt mit Überschrift.
pub(crate) fn section(title: &'static str, c: &Colors) -> Div {
    div().flex().flex_col().child(
        div()
            .mb_1()
            .type_scale(TEXT_SMALL)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c.muted)
            .child(title),
    )
}

/// Zeile, die als Ganzes ein Schalter ist.
pub(crate) fn switch_row(
    id: &'static str,
    title: &'static str,
    text: &'static str,
    checked: bool,
    cx: &App,
) -> Stateful<Div> {
    let c = colors(cx);
    let knob = div()
        .flex_none()
        .w(px(44.))
        .h(px(26.))
        .p(px(3.))
        .flex()
        .rounded(px(13.))
        .bg(if checked { c.primary } else { c.edge })
        .when(checked, |track| track.justify_end())
        .child(div().size(px(20.)).rounded_full().bg(c.panel));
    setting_row(title, text, &c)
        .child(knob)
        .id(id)
        .role(Role::Switch)
        .aria_label(title)
        .aria_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        })
        .tab_index(0)
        .focus_visible(|row| row.border_color(c.text))
        .cursor_pointer()
}

/// Zeile mit Titel und Erklärung; das Bedienelement folgt als Kind rechts.
pub(crate) fn setting_row(title: &'static str, text: impl Into<SharedString>, c: &Colors) -> Div {
    div()
        .min_h(px(64.))
        .py_2()
        .flex()
        .items_center()
        .gap_4()
        .border_b_1()
        .border_color(c.line)
        .child(
            div().flex_1().min_w_0().child(title).child(
                div()
                    .type_scale(TEXT_SMALL)
                    .text_color(c.muted)
                    .child(text.into()),
            ),
        )
}

fn tile_grid() -> Div {
    div().flex().flex_wrap().gap_3()
}

/// Auswahlkachel mit Vorschau und Namen.
fn tile(
    id: impl Into<ElementId>,
    name: &'static str,
    selected: bool,
    sample: Div,
    cx: &App,
) -> Stateful<Div> {
    let c = colors(cx);
    let frame = if selected { c.text } else { c.line };
    div()
        .id(id)
        .role(Role::RadioButton)
        .aria_label(name)
        .aria_selected(selected)
        .tab_index(0)
        .flex_none()
        .w(px(94.))
        .flex()
        .flex_col()
        .gap_1()
        .cursor_pointer()
        .child(
            // Der Rahmen ist immer gleich breit, sonst verschiebt die Auswahl etwas.
            div()
                .h(px(60.))
                .p(px(2.))
                .rounded(RADIUS)
                .border_2()
                .border_color(frame)
                .child(sample.rounded(px(8.))),
        )
        .child(
            div()
                .type_scale(TEXT_CAPTION)
                .text_center()
                .truncate()
                .map(|label| {
                    if selected {
                        label.font_weight(FontWeight::SEMIBOLD)
                    } else {
                        label.text_color(c.muted)
                    }
                })
                .child(name),
        )
}

/// Kleine Unterhaltung in den Farben des Schemas.
fn theme_sample(theme: &ThemeDef, dark: bool) -> Div {
    let c = Colors::from(if dark { &theme.dark } else { &theme.light });
    let bubble = |width: f32, color: Hsla| div().w(px(width)).h(px(13.)).rounded(px(6.)).bg(color);
    div()
        .size_full()
        .px_2()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(5.))
        .bg(c.chat)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(bubble(38., c.incoming))
                .child(div().size(px(8.)).rounded_full().bg(c.signal)),
        )
        .child(div().flex().justify_end().child(bubble(46., c.out)))
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::{Appearance, Background, Settings};

    #[test]
    fn files_from_older_versions_still_load() {
        let parsed = Settings::parse("dark=false\nnotifications=false\npreview=true\n");
        assert_eq!(
            parsed,
            Settings {
                appearance: Appearance::Light,
                notifications: false,
                ..Settings::default()
            }
        );
        assert_eq!(Settings::parse("dark=true").appearance, Appearance::Dark);
    }

    #[test]
    fn unknown_or_broken_lines_keep_defaults() {
        let parsed = Settings::parse(
            "appearance=bunt\ntheme=neon\nbackground=muster:nix\nnotifications=vielleicht\nx=true\n",
        );
        assert_eq!(parsed, Settings::default());
    }

    #[test]
    fn settings_survive_saving() {
        let settings = Settings {
            appearance: Appearance::Dark,
            theme: "ozean",
            background: Background::Image,
            background_image: Some("/bilder/a=b und c.png".into()),
            notifications: false,
            preview: false,
            check_updates: false,
            prereleases: true,
        };
        assert_eq!(Settings::parse(&settings.serialize()), settings);
    }

    #[test]
    fn a_path_cannot_add_lines() {
        let settings = Settings {
            background_image: Some("/x\npreview=false".into()),
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&settings.serialize()), Settings::default());
    }
}
