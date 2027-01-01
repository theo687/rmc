//! Flächen über der ganzen App: die Großansicht eines Bildes und die Vorschau
//! vor dem Senden.

use std::{collections::VecDeque, io::Read as _, path::PathBuf, sync::Arc};

use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::{prelude::FluentBuilder as _, *};
use rmc_core::Command;

use crate::{
    app::AppView,
    attachments::{file_size, image_format},
    theme::{
        Glyph, RADIUS, RADIUS_LARGE, TEXT_BODY, TEXT_SMALL, TEXT_TITLE, TypeScale as _, colors,
    },
    widgets::{DIALOG_BUTTON, Look, glyph, icon_button, pill},
};

/// So viel nimmt der Kern höchstens an.
const MAX_UPLOAD: u64 = 100 * 1024 * 1024;

/// Ein groß geöffnetes Bild aus der Unterhaltung.
pub(crate) struct Lightbox {
    room_id: String,
    key: String,
    filename: String,
    /// Bis das Original da ist, steht hier das Vorschaubild.
    image: Option<Arc<Image>>,
    original: Option<Arc<Image>>,
    loading: bool,
}

/// Die ausgewählte Datei, die noch nicht gesendet ist.
struct Picked {
    path: PathBuf,
    size: Option<u64>,
    image: Option<Arc<Image>>,
    loading: bool,
    /// Warum sie sich nicht senden lässt.
    problem: Option<SharedString>,
}

impl Picked {
    fn name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// Ausgewählte Dateien, die nacheinander bestätigt werden.
pub(crate) struct Upload {
    room_id: String,
    /// Antwortziel; gilt für die erste Datei.
    reply_to: Option<String>,
    current: Picked,
    waiting: VecDeque<PathBuf>,
    position: usize,
    total: usize,
    caption: Entity<TextareaState>,
    /// Der Untertext stammt aus dem Eingabefeld und wird dort dann geleert.
    from_composer: bool,
    _enter: Subscription,
}

/// Liest die Datei für die Vorschau. Blockiert.
fn read_picked(path: PathBuf) -> Picked {
    let mut picked = Picked {
        path,
        size: None,
        image: None,
        loading: false,
        problem: None,
    };
    let read = || -> std::io::Result<(u64, Option<Vec<u8>>)> {
        let metadata = std::fs::metadata(&picked.path)?;
        if !metadata.is_file() {
            return Err(std::io::Error::other("Das ist keine Datei"));
        }
        let size = metadata.len();
        if size > MAX_UPLOAD {
            return Ok((size, None));
        }
        // Erst der Anfang: nur Bilder werden ganz gelesen.
        let mut file = std::fs::File::open(&picked.path)?;
        let mut data = Vec::new();
        file.by_ref().take(16).read_to_end(&mut data)?;
        if image_format(&data).is_none() {
            return Ok((size, None));
        }
        file.read_to_end(&mut data)?;
        Ok((size, Some(data)))
    };
    match read() {
        Ok((size, data)) => {
            picked.size = Some(size);
            if size > MAX_UPLOAD {
                picked.problem = Some("Die Datei ist größer als 100 MB.".into());
            }
            picked.image = data.and_then(|bytes| {
                let format = image_format(&bytes)?;
                Some(Arc::new(Image::from_bytes(format, bytes)))
            });
        }
        Err(error) => picked.problem = Some(format!("Nicht lesbar: {error}").into()),
    }
    picked
}

fn placeholder_for(path: PathBuf) -> Picked {
    Picked {
        path,
        size: None,
        image: None,
        loading: true,
        problem: None,
    }
}

impl AppView {
    pub(crate) fn open_lightbox(
        &mut self,
        key: String,
        filename: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(room_id) = self.open.active().map(str::to_owned) else {
            return;
        };
        self.close_lightbox(cx);
        self.lightbox = Some(Lightbox {
            image: self.thumbnails.image(&room_id, &key),
            room_id: room_id.clone(),
            key: key.clone(),
            filename,
            original: None,
            loading: true,
        });
        (self.send)(Command::FetchImage { room_id, key });
        self.focus_view(window, cx);
    }

    pub(crate) fn close_lightbox(&mut self, cx: &mut App) {
        // Das Vorschaubild gehört dem Cache, nur das Original wird frei.
        if let Some(image) = self.lightbox.take().and_then(|open| open.original) {
            image.remove_asset(cx);
        }
    }

    pub(crate) fn image_loaded(&mut self, room_id: &str, key: &str, data: Option<Arc<Vec<u8>>>) {
        let Some(open) = self
            .lightbox
            .as_mut()
            .filter(|open| open.room_id == room_id && open.key == key)
        else {
            return;
        };
        open.loading = false;
        open.original = data.and_then(|bytes| {
            let format = image_format(&bytes)?;
            Some(Arc::new(Image::from_bytes(format, bytes.to_vec())))
        });
    }

    /// Zeigt die ausgewählten Dateien, ohne sie schon zu senden.
    pub(crate) fn preview_upload(
        &mut self,
        room_id: String,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Inzwischen abgemeldet oder woanders: dann nichts anbieten.
        if self.open.active() != Some(room_id.as_str()) {
            return;
        }
        let total = paths.len();
        let mut waiting: VecDeque<_> = paths.into();
        let Some(first) = waiting.pop_front() else {
            return;
        };
        self.cancel_upload(cx);
        // Schon Getipptes wird zum Untertext, außer beim Bearbeiten.
        let typed = match self.editing {
            Some(_) => String::new(),
            None => self.composer.read(cx).value().to_string(),
        };
        let from_composer = !typed.trim().is_empty();
        let caption = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 4)
                .submit_on_enter(true)
                .placeholder("Untertext hinzufügen (optional)")
        });
        caption.update(cx, |caption, cx| {
            if from_composer {
                caption.set_value(typed, window, cx);
            }
            caption.focus(window, cx);
        });
        let enter = cx.subscribe_in(&caption, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                this.send_upload(window, cx);
            }
        });
        self.upload = Some(Upload {
            room_id,
            reply_to: self.reply_to.as_ref().map(|reply| reply.key.clone()),
            current: placeholder_for(first.clone()),
            waiting,
            position: 1,
            total,
            caption,
            from_composer,
            _enter: enter,
        });
        self.load_picked(first, cx);
        cx.notify();
    }

    fn load_picked(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async move { read_picked(path) });
        cx.spawn(async move |view, cx| {
            let picked = read.await;
            let _ = view.update(cx, |this, cx| {
                if let Some(upload) = &mut this.upload
                    && upload.current.loading
                    && upload.current.path == picked.path
                {
                    upload.current = picked;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn cancel_upload(&mut self, cx: &mut App) {
        if let Some(image) = self.upload.take().and_then(|upload| upload.current.image) {
            image.remove_asset(cx);
        }
    }

    fn send_upload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(upload) = &mut self.upload else {
            return;
        };
        if upload.current.loading || upload.current.problem.is_some() {
            return;
        }
        let text = upload.caption.read(cx).value().trim().to_owned();
        let reply_to = upload.reply_to.take();
        let from_composer = std::mem::take(&mut upload.from_composer);
        (self.send)(Command::SendFile {
            room_id: upload.room_id.clone(),
            path: upload.current.path.clone(),
            caption: (!text.is_empty()).then_some(text),
            reply_to: reply_to.clone(),
        });
        if from_composer {
            self.composer
                .update(cx, |composer, cx| composer.set_value("", window, cx));
        }
        if reply_to.is_some() {
            self.reply_to = None;
        }
        self.scroller
            .update(cx, |scroller, cx| scroller.scroll_to_end(cx));
        self.next_upload(window, cx);
    }

    /// Weiter zur nächsten Datei; nach der letzten schließt die Vorschau.
    fn next_upload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(upload) = &mut self.upload else {
            return;
        };
        let Some(path) = upload.waiting.pop_front() else {
            self.cancel_upload(cx);
            self.focus_view(window, cx);
            return;
        };
        upload.position += 1;
        let previous = std::mem::replace(&mut upload.current, placeholder_for(path.clone()));
        upload
            .caption
            .update(cx, |caption, cx| caption.set_value("", window, cx));
        if let Some(image) = previous.image {
            image.remove_asset(cx);
        }
        self.load_picked(path, cx);
        cx.notify();
    }

    /// Die oberste Fläche dieses Moduls, falls eine offen ist.
    pub(crate) fn media_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(upload) = &self.upload {
            return Some(self.upload_view(upload, cx).into_any_element());
        }
        let open = self.lightbox.as_ref()?;
        Some(self.lightbox_view(open, cx).into_any_element())
    }

    fn lightbox_view(&self, open: &Lightbox, cx: &mut Context<Self>) -> Stateful<Div> {
        let white = white();
        let (key, name) = (open.key.clone(), open.filename.clone());
        let image = open.original.clone().or_else(|| open.image.clone());
        let status = if open.loading {
            Some("Original wird geladen…")
        } else if open.original.is_none() {
            Some("Das Original konnte nicht geladen werden.")
        } else {
            None
        };
        // Der dunkle Grund bleibt in jedem Theme dunkel.
        let tool = |id: &'static str, symbol, label: &'static str| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .tab_index(0)
                .flex_none()
                .size(px(44.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(RADIUS)
                .cursor_pointer()
                .hover(|button| button.bg(rgba(0xFFFFFF26)))
                .child(glyph(symbol, px(20.)))
        };
        div()
            .id("lightbox")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .flex_col()
            .bg(rgba(0x07080AFA))
            .text_color(white)
            // Ein Klick neben das Bild schließt.
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_lightbox(cx);
                cx.notify();
            }))
            .child(
                div()
                    .flex_none()
                    .h(px(60.))
                    .pl_5()
                    .pr_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(open.filename.clone()),
                    )
                    .child(
                        tool("lightbox-save", Glyph::Download, "Speichern unter…").on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_attachment(key.clone(), &name, cx);
                            }),
                        ),
                    )
                    .child(tool("lightbox-close", Glyph::Close, "Schließen")),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px_5()
                    .pb_2()
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|stage| match image {
                        Some(image) => stage.child(
                            img(image)
                                .id("lightbox-image")
                                .size_full()
                                .object_fit(ObjectFit::ScaleDown),
                        ),
                        None => stage.child(glyph(Glyph::Image, px(32.))),
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .h(px(32.))
                    .text_center()
                    .type_scale(TEXT_SMALL)
                    .children(status),
            )
    }

    fn upload_view(&self, upload: &Upload, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = colors(cx);
        let picked = &upload.current;
        let title = match (&picked.image, upload.total) {
            (Some(_), 1) => "Bild senden".to_owned(),
            (None, 1) => "Datei senden".to_owned(),
            (_, total) => format!("Senden ({} von {total})", upload.position),
        };
        let detail = match picked.size {
            Some(size) => format!("{} · {}", picked.name(), file_size(size)),
            None => picked.name(),
        };
        let preview = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .rounded(RADIUS)
            .overflow_hidden()
            .bg(c.field)
            .text_color(c.muted)
            .map(|stage| match &picked.image {
                Some(image) => stage.child(
                    img(image.clone())
                        .size_full()
                        .object_fit(ObjectFit::ScaleDown),
                ),
                None if picked.loading => stage.child("Wird gelesen…"),
                None => stage.child(glyph(Glyph::File, px(40.))),
            });
        let ready = !picked.loading && picked.problem.is_none();
        let card = div()
            .id("upload-card")
            .occlude()
            .w(px(760.))
            .max_w_full()
            .h_full()
            .p_5()
            .flex()
            .flex_col()
            .gap_3()
            .rounded(RADIUS_LARGE)
            .bg(c.panel)
            .shadow(c.pop())
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .type_scale(TEXT_TITLE)
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(
                        icon_button("upload-close", Glyph::Close, px(36.), "Abbrechen", cx)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cancel_upload(cx);
                                this.focus_view(window, cx);
                            })),
                    ),
            )
            .child(preview)
            .child(
                div()
                    .truncate()
                    .type_scale(TEXT_SMALL)
                    .text_color(c.muted)
                    .child(detail),
            )
            .children(
                picked
                    .problem
                    .clone()
                    .map(|problem| div().text_color(c.danger).child(problem)),
            )
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .rounded(px(20.))
                    .bg(c.field)
                    .child(
                        Textarea::new(&upload.caption)
                            .appearance(false)
                            .text_size(TEXT_BODY.0)
                            .line_height(px(22.)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .when(upload.total > 1, |actions| {
                        actions.child(
                            pill(
                                "upload-skip",
                                "Diese auslassen",
                                Look::Quiet,
                                DIALOG_BUTTON,
                                cx,
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.next_upload(window, cx)),
                            ),
                        )
                    })
                    .child(
                        pill("upload-send", "Senden", Look::Primary, DIALOG_BUTTON, cx)
                            .when(!ready, |button| button.opacity(0.5))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.send_upload(window, cx)),
                            ),
                    ),
            );
        // Kein Schließen durch Klick daneben: der Untertext ginge verloren.
        div()
            .id("upload")
            .absolute()
            .inset_0()
            .occlude()
            .p_5()
            .flex()
            .justify_center()
            .bg(c.scrim)
            .child(card)
    }
}
