//! Widgets eines Raums: Liste, Anlegen und das geöffnete Widget.

use std::collections::HashSet;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use rmc_core::{Command, CoreEvent, RoomWidget};
use tokio::sync::mpsc::unbounded_channel;

use crate::{
    app::AppView,
    login::form_field,
    settings::{section, settings_page},
    theme::{Colors, Glyph, HEADER_HEIGHT, RADIUS, TEXT_HEAD, TEXT_SMALL, TypeScale as _, colors},
    webview::{DEMO_URL, EMBEDDED, Page, PageEvent},
    widgets::{Look, hairline, icon_button, pill, placeholder},
};

/// Die Widget-Seite eines Raums, im Hauptbereich.
pub(crate) struct WidgetPanel {
    room_id: String,
    /// `None`, bis der Kern geantwortet hat.
    list: Option<Vec<RoomWidget>>,
    can_manage: bool,
    load_error: Option<SharedString>,
    name: Entity<InputState>,
    url: Entity<InputState>,
    form_error: Option<SharedString>,
    /// Widget, dessen Entfernen noch bestätigt werden muss.
    removing: Option<String>,
    open: Option<OpenWidget>,
    _subscriptions: Vec<Subscription>,
}

struct OpenWidget {
    session: u64,
    widget: RoomWidget,
    /// Erst nach Zustimmung: die Seite erfährt Name und Matrix-ID.
    trusted: bool,
    url: Option<String>,
    page: Option<Page>,
    page_error: Option<SharedString>,
    /// Rechte, um die das Widget gerade bittet.
    wanted: Option<Vec<String>>,
}

/// Merker für die ganze Laufzeit.
#[derive(Default)]
pub(crate) struct WidgetMemory {
    last_session: u64,
    /// Raum, Widget und Adresse, denen schon zugestimmt wurde.
    trusted: HashSet<(String, String, String)>,
}

/// Die Adresse ohne Pfad, zum Anzeigen.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

impl AppView {
    pub(crate) fn open_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(room_id) = self.open.active().map(str::to_owned) else {
            return;
        };
        self.room_menu = false;
        self.message_search = None;
        self.close_room_settings();
        self.close_widgets();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("z. B. Notizblock"));
        let url = cx.new(|cx| InputState::new(window, cx).placeholder("https://…"));
        let submit = |this: &mut Self,
                      _: &Entity<InputState>,
                      event: &InputEvent,
                      window: &mut Window,
                      cx: &mut Context<Self>| match event {
            InputEvent::PressEnter { .. } => this.add_widget(window, cx),
            InputEvent::Change => {
                if let Some(panel) = &mut this.widgets {
                    panel.form_error = None;
                }
                cx.notify();
            }
            _ => cx.notify(),
        };
        let subscriptions = vec![
            cx.subscribe_in(&name, window, submit),
            cx.subscribe_in(&url, window, submit),
        ];
        (self.send)(Command::LoadWidgets {
            room_id: room_id.clone(),
        });
        self.widgets = Some(WidgetPanel {
            room_id,
            list: None,
            can_manage: false,
            load_error: None,
            name,
            url,
            form_error: None,
            removing: None,
            open: None,
            _subscriptions: subscriptions,
        });
        self.focus_view(window, cx);
    }

    pub(crate) fn close_widgets(&mut self) {
        self.close_widget();
        self.widgets = None;
    }

    /// Zurück zur Liste.
    pub(crate) fn close_widget(&mut self) {
        if let Some(open) = self.widgets.as_mut().and_then(|panel| panel.open.take()) {
            (self.send)(Command::StopWidget {
                session: open.session,
            });
        }
    }

    /// Esc: erst das Widget, dann die Seite.
    pub(crate) fn escape_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .widgets
            .as_ref()
            .is_some_and(|panel| panel.open.is_some())
        {
            self.close_widget();
        } else {
            self.widgets = None;
        }
        self.focus_view(window, cx);
    }

    fn add_widget(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &mut self.widgets else {
            return;
        };
        if !panel.can_manage {
            return;
        }
        let name = panel.name.read(cx).value().trim().to_owned();
        let url = panel.url.read(cx).value().trim().to_owned();
        if name.is_empty() {
            panel.form_error = Some("Gib dem Widget einen Namen.".into());
        } else if let Err(error) = rmc_core::check_widget_url(&url) {
            panel.form_error = Some(error.into());
        } else {
            (self.send)(Command::AddWidget {
                room_id: panel.room_id.clone(),
                name,
                url,
            });
            for field in [&panel.name, &panel.url] {
                field.update(cx, |input, cx| input.set_value("", window, cx));
            }
        }
        cx.notify();
    }

    pub(crate) fn show_widget(&mut self, widget: RoomWidget, cx: &mut Context<Self>) {
        self.close_widget();
        let own = matches!(&self.session, rmc_core::SessionState::LoggedIn { user_id }
            if *user_id == widget.added_by);
        let Some(panel) = &mut self.widgets else {
            return;
        };
        self.widget_memory.last_session += 1;
        let key = (panel.room_id.clone(), widget.id.clone(), widget.url.clone());
        let trusted = own || self.widget_memory.trusted.contains(&key);
        panel.open = Some(OpenWidget {
            session: self.widget_memory.last_session,
            widget,
            trusted: false,
            url: None,
            page: None,
            page_error: None,
            wanted: None,
        });
        if trusted {
            self.trust_widget(cx);
        }
        cx.notify();
    }

    pub(crate) fn trust_widget(&mut self, cx: &mut Context<Self>) {
        let dark = self.settings.is_dark(self.system_appearance);
        let Some(panel) = &mut self.widgets else {
            return;
        };
        let Some(open) = &mut panel.open else {
            return;
        };
        open.trusted = true;
        self.widget_memory.trusted.insert((
            panel.room_id.clone(),
            open.widget.id.clone(),
            open.widget.url.clone(),
        ));
        (self.send)(Command::StartWidget {
            session: open.session,
            room_id: panel.room_id.clone(),
            widget: open.widget.clone(),
            dark,
        });
        cx.notify();
    }

    fn open_widget(&mut self, session: u64) -> Option<&mut OpenWidget> {
        self.widgets
            .as_mut()?
            .open
            .as_mut()
            .filter(|open| open.session == session)
    }

    /// Ereignisse des Kerns zu Widgets.
    pub(crate) fn widget_event(&mut self, event: CoreEvent, cx: &mut Context<Self>) {
        match event {
            CoreEvent::Widgets {
                room_id,
                widgets,
                can_manage,
                error,
            } => {
                if let Some(panel) = self.widgets.as_mut().filter(|p| p.room_id == room_id) {
                    // Ein inzwischen entferntes Widget bleibt nicht offen.
                    let gone = panel
                        .open
                        .as_ref()
                        .is_some_and(|open| !widgets.iter().any(|w| w.id == open.widget.id));
                    panel.list = Some(widgets);
                    panel.can_manage = can_manage;
                    panel.load_error = error.map(Into::into);
                    if gone {
                        self.close_widget();
                    }
                }
            }
            CoreEvent::WidgetReady { session, url } => {
                if let Some(open) = self.open_widget(session) {
                    open.url = Some(url);
                }
            }
            CoreEvent::WidgetMessage { session, message } => {
                if let Some(page) = self
                    .open_widget(session)
                    .and_then(|open| open.page.as_ref())
                {
                    page.deliver(&message, cx);
                }
            }
            CoreEvent::WidgetCapabilities { session, items } => {
                if let Some(open) = self.open_widget(session) {
                    open.wanted = Some(items);
                }
            }
            _ => {}
        }
    }

    /// Legt die Webansicht an, sobald die Adresse da ist; braucht das Fenster.
    pub(crate) fn attach_widget_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let data_dir = self
            .settings_path
            .as_deref()
            .and_then(|path| path.parent())
            .map_or_else(
                || std::env::temp_dir().join("rmc-demo-webview"),
                |dir| dir.join("webview"),
            );
        let Some(open) = self.widgets.as_mut().and_then(|p| p.open.as_mut()) else {
            return;
        };
        let session = open.session;
        let Some(url) = open.url.as_deref() else {
            return;
        };
        if !EMBEDDED || open.page.is_some() || open.page_error.is_some() {
            return;
        }
        let (sender, mut receiver) = unbounded_channel();
        match Page::open(url, &data_dir, sender, window, cx) {
            Ok(page) => {
                open.page = Some(page);
                cx.spawn(async move |view, cx| {
                    while let Some(event) = receiver.recv().await {
                        let alive = view.update(cx, |this, _| {
                            if this.open_widget(session).is_none() {
                                return false;
                            }
                            (this.send)(match event {
                                PageEvent::Loaded => Command::WidgetLoaded { session },
                                PageEvent::Message(message) => {
                                    Command::WidgetMessage { session, message }
                                }
                            });
                            true
                        });
                        if !matches!(alive, Ok(true)) {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(error) => open.page_error = Some(error.into()),
        }
        cx.notify();
    }

    /// Blendet die Webansicht aus, solange etwas darüber liegen muss.
    pub(crate) fn update_widget_visibility(&mut self, covered: bool, cx: &mut Context<Self>) {
        if let Some(page) = self
            .widgets
            .as_ref()
            .and_then(|panel| panel.open.as_ref())
            .and_then(|open| open.page.as_ref())
        {
            page.set_visible(!covered, cx);
        }
    }

    /// Für den Starttest: das erste Widget öffnen und zustimmen.
    pub(crate) fn run_widget_demo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.widgets.is_none() {
            let Some(room_id) = self
                .rooms
                .iter()
                .find(|r| !r.is_invite)
                .map(|r| r.id.clone())
            else {
                return;
            };
            self.open_room(room_id, window, cx);
            self.open_widgets(window, cx);
            return;
        }
        let first = self.widgets.as_ref().and_then(|panel| {
            panel.open.is_none().then(|| {
                panel
                    .list
                    .iter()
                    .flatten()
                    .find(|widget| widget.url == DEMO_URL)
                    .cloned()
            })?
        });
        if let Some(widget) = first {
            self.show_widget(widget, cx);
            self.trust_widget(cx);
        }
    }

    pub(crate) fn render_widgets(
        &self,
        panel: &WidgetPanel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        match &panel.open {
            Some(open) => self.render_open_widget(open, cx),
            None => self.render_widget_list(panel, window, cx),
        }
    }

    fn render_widget_list(
        &self,
        panel: &WidgetPanel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = colors(cx);
        let mut list = section("In diesem Raum", &c);
        match (&panel.list, &panel.load_error) {
            (None, _) => list = list.child(div().text_color(c.muted).child("Wird geladen…")),
            (Some(_), Some(error)) => {
                list = list.child(div().text_color(c.danger).child(error.clone()));
            }
            (Some(widgets), None) if widgets.is_empty() => {
                list = list.child(
                    div()
                        .text_color(c.muted)
                        .child("Hier gibt es noch keine Widgets."),
                );
            }
            (Some(widgets), None) => {
                for (index, widget) in widgets.iter().enumerate() {
                    list = list.child(self.widget_row(panel, index, widget, &c, cx));
                }
            }
        }
        let mut parts = vec![list];
        if panel.can_manage {
            parts.push(
                section("Widget hinzufügen", &c)
                    .gap_3()
                    .child(form_field(
                        "Name",
                        &panel.name,
                        false,
                        false,
                        false,
                        window,
                        cx,
                    ))
                    .child(form_field(
                        "Adresse",
                        &panel.url,
                        false,
                        false,
                        panel.form_error.is_some(),
                        window,
                        cx,
                    ))
                    .children(panel.form_error.clone().map(|error| {
                        div()
                            .type_scale(TEXT_SMALL)
                            .text_color(c.danger)
                            .child(error)
                    }))
                    .child(
                        div().flex().child(
                            pill(
                                "add-widget",
                                "Für alle hinzufügen",
                                Look::Primary,
                                px(40.),
                                cx,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.add_widget(window, cx);
                                },
                            )),
                        ),
                    ),
            );
        }
        let close = icon_button(
            "close-widgets",
            Glyph::Close,
            px(44.),
            "Widgets schließen (Esc)",
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| this.escape_widgets(window, cx)));
        settings_page("Widgets", close, parts, cx)
    }

    fn widget_row(
        &self,
        panel: &WidgetPanel,
        index: usize,
        widget: &RoomWidget,
        c: &Colors,
        cx: &mut Context<Self>,
    ) -> Div {
        let sure = panel.removing.as_ref() == Some(&widget.id);
        let open = {
            let widget = widget.clone();
            pill(("open-widget", index), "Öffnen", Look::Edge, px(36.), cx)
                .on_click(cx.listener(move |this, _, _, cx| this.show_widget(widget.clone(), cx)))
        };
        let remove = panel.can_manage.then(|| {
            let id = widget.id.clone();
            let label = if sure {
                "Wirklich entfernen?"
            } else {
                "Entfernen"
            };
            pill(("remove-widget", index), label, Look::Warn, px(36.), cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    let Some(panel) = &mut this.widgets else {
                        return;
                    };
                    if panel.removing.as_ref() == Some(&id) {
                        panel.removing = None;
                        (this.send)(Command::RemoveWidget {
                            room_id: panel.room_id.clone(),
                            widget_id: id.clone(),
                        });
                    } else {
                        panel.removing = Some(id.clone());
                    }
                    cx.notify();
                },
            ))
        });
        div()
            .min_h(px(64.))
            .py_2()
            .flex()
            .items_center()
            .gap_3()
            .border_b_1()
            .border_color(c.line)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(widget.name.clone()))
                    .child(
                        div()
                            .truncate()
                            .type_scale(TEXT_SMALL)
                            .text_color(c.muted)
                            .child(host(&widget.url).to_owned()),
                    ),
            )
            .children(remove)
            .child(open)
    }

    fn render_open_widget(&self, open: &OpenWidget, cx: &mut Context<Self>) -> Div {
        let c = colors(cx);
        let header = div()
            .flex_none()
            .h(HEADER_HEIGHT)
            .px_3()
            .flex()
            .items_center()
            .gap_2()
            .child(
                icon_button("widget-back", Glyph::Back, px(44.), "Zur Liste (Esc)", cx)
                    .on_click(cx.listener(|this, _, window, cx| this.escape_widgets(window, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .type_scale(TEXT_HEAD)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(open.widget.name.clone()),
            )
            .child(
                icon_button(
                    "close-widget-page",
                    Glyph::Close,
                    px(44.),
                    "Widgets schließen",
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_widgets();
                    this.focus_view(window, cx);
                })),
            );
        let body = if !open.trusted {
            self.widget_consent(open, cx)
        } else if let Some(error) = &open.page_error {
            placeholder("Widget nicht geöffnet", error.clone(), cx)
        } else if let Some(page) = &open.page {
            div().flex_1().min_h_0().p_1().child(page.element())
        } else if let (false, Some(url)) = (EMBEDDED, &open.url) {
            let url = url.clone();
            placeholder(
                "Im Browser öffnen",
                "Eingebettete Widgets gibt es bisher nur unter Windows. Im Browser fehlt \
                 die Verbindung zum Raum.",
                cx,
            )
            .child(
                pill(
                    "widget-browser",
                    "Im Browser öffnen",
                    Look::Primary,
                    px(40.),
                    cx,
                )
                .on_click(move |_, _, cx| cx.open_url(&url)),
            )
        } else {
            placeholder("Widget wird geladen…", "", cx)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(hairline(cx))
            .children(
                open.wanted
                    .as_ref()
                    .map(|items| self.capability_bar(open.session, items, &c, cx)),
            )
            .child(body)
    }

    fn widget_consent(&self, open: &OpenWidget, cx: &mut Context<Self>) -> Div {
        let text = format!(
            "{} hat es hinzugefügt. Es wird von {} geladen und kann dabei deinen Namen, \
             deine Matrix-ID und die Raum-ID erfahren.",
            open.widget.added_by,
            host(&open.widget.url),
        );
        placeholder("Dieses Widget laden?", text, cx).child(
            pill("trust-widget", "Widget laden", Look::Primary, px(40.), cx)
                .mt_4()
                .on_click(cx.listener(|this, _, _, cx| this.trust_widget(cx))),
        )
    }

    /// Steht über der Seite statt als Dialog, weil die Webansicht alles verdeckt,
    /// was GPUI darüber zeichnet.
    fn capability_bar(
        &self,
        session: u64,
        items: &[String],
        c: &Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let answer = |allow: bool| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                if let Some(open) = this.open_widget(session) {
                    open.wanted = None;
                    (this.send)(Command::AnswerWidgetCapabilities { session, allow });
                }
                cx.notify();
            })
        };
        let (allow, deny) = (answer(true), answer(false));
        div()
            .id("widget-capabilities")
            .flex_none()
            .max_h(px(220.))
            .overflow_y_scroll()
            .m_2()
            .p_3()
            .rounded(RADIUS)
            .border_1()
            .border_color(c.edge)
            .bg(c.panel)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Das Widget bittet um diese Rechte:"),
            )
            .children(items.iter().map(|item| {
                div()
                    .type_scale(TEXT_SMALL)
                    .text_color(c.muted)
                    .child(format!("• {item}"))
            }))
            .child(
                div()
                    .mt_2()
                    .flex()
                    .gap_2()
                    .child(
                        pill("widget-allow", "Erlauben", Look::Primary, px(36.), cx)
                            .on_click(allow),
                    )
                    .child(pill("widget-deny", "Ablehnen", Look::Edge, px(36.), cx).on_click(deny)),
            )
    }
}
