//! Anhänge: Vorschaubilder, Speichern und Senden.

use std::{collections::VecDeque, path::PathBuf, sync::Arc};

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::*;
use rmc_core::{Attachment, AttachmentKind, Command};

use crate::{
    app::AppView,
    theme::{TEXT_CAPTION, TEXT_LABEL},
    widgets::icon_button,
};

/// Höchstzahl gehaltener Vorschaubilder.
const THUMBNAIL_LIMIT: usize = 40;
const PREVIEW_WIDTH: f32 = 360.;
const PREVIEW_HEIGHT: f32 = 240.;

struct Thumbnail {
    room_id: String,
    key: String,
    /// `None`, solange geladen wird oder wenn es keine Vorschau gibt.
    image: Option<Arc<Image>>,
}

/// Kleiner Bildcache; verdrängt das älteste Bild.
#[derive(Default)]
pub(crate) struct Thumbnails {
    entries: VecDeque<Thumbnail>,
}

impl Thumbnails {
    fn get(&self, room_id: &str, key: &str) -> Option<&Thumbnail> {
        self.entries
            .iter()
            .find(|t| t.room_id == room_id && t.key == key)
    }

    /// Legt einen Platzhalter an und gibt das verdrängte Bild zurück.
    fn reserve(&mut self, room_id: String, key: String) -> Option<Arc<Image>> {
        self.entries.push_back(Thumbnail {
            room_id,
            key,
            image: None,
        });
        if self.entries.len() > THUMBNAIL_LIMIT {
            self.entries.pop_front()?.image
        } else {
            None
        }
    }

    pub fn fill(&mut self, room_id: &str, key: &str, data: Option<Arc<Vec<u8>>>) {
        let entry = self
            .entries
            .iter_mut()
            .find(|t| t.room_id == room_id && t.key == key);
        if let Some(entry) = entry {
            entry.image = data.and_then(|bytes| {
                let format = image_format(&bytes)?;
                Some(Arc::new(Image::from_bytes(format, bytes.to_vec())))
            });
        }
    }

    /// Gibt alle Bilder frei.
    pub fn clear(&mut self, cx: &mut App) {
        for image in self.entries.drain(..).filter_map(|t| t.image) {
            image.remove_asset(cx);
        }
    }
}

/// Der Kern stellt dem Text `[Bild]`, `[Datei]` usw. voran. Ohne eigene
/// Bildunterschrift steht darin nur der Dateiname, den der Anhang schon zeigt.
pub(crate) fn is_only_file_name(body: &str, attachment: &Attachment) -> bool {
    let body = ["[Bild] ", "[Datei] ", "[Audio] ", "[Video] "]
        .iter()
        .find_map(|prefix| body.strip_prefix(prefix))
        .unwrap_or(body);
    body == attachment.filename
}

/// Erkennt das Format am Inhalt. SVG wird bewusst nicht dargestellt.
fn image_format(bytes: &[u8]) -> Option<ImageFormat> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some(ImageFormat::Png),
        [0xff, 0xd8, 0xff, ..] => Some(ImageFormat::Jpeg),
        [b'G', b'I', b'F', b'8', ..] => Some(ImageFormat::Gif),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some(ImageFormat::Webp),
        _ => None,
    }
}

/// Feste Vorschaugröße aus den Angaben des Absenders, damit nichts springt.
fn preview_size(width: Option<u32>, height: Option<u32>) -> (f32, f32) {
    match (width, height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => {
            let (w, h) = (w as f32, h as f32);
            let scale = (PREVIEW_WIDTH / w).min(PREVIEW_HEIGHT / h).min(1.);
            ((w * scale).max(48.), (h * scale).max(48.))
        }
        _ => (PREVIEW_WIDTH, PREVIEW_HEIGHT),
    }
}

fn file_size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.0} kB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

/// Nur der letzte Bestandteil; der Name stammt vom Absender.
fn safe_file_name(name: &str) -> &str {
    name.rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .unwrap_or("Anhang")
}

impl AppView {
    /// Fordert das Vorschaubild an, sobald die Zeile zum ersten Mal sichtbar ist.
    pub(crate) fn request_thumbnail(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(room_id) = self.open.active().map(str::to_owned) else {
            return;
        };
        if self.thumbnails.get(&room_id, key).is_some() {
            return;
        }
        if let Some(evicted) = self.thumbnails.reserve(room_id.clone(), key.to_owned()) {
            evicted.remove_asset(cx);
        }
        (self.send)(Command::FetchThumbnail {
            room_id,
            key: key.to_owned(),
        });
    }

    pub(crate) fn render_attachment(
        &self,
        key: &str,
        attachment: &Attachment,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let (muted, border, radius) = (theme.muted_foreground, theme.border, theme.radius);
        let (icon, kind, previewable) = match attachment.kind {
            AttachmentKind::Image => (IconName::Image, "Bild", true),
            AttachmentKind::Video => (IconName::Film, "Video", true),
            AttachmentKind::Audio => (IconName::Music, "Audio", false),
            AttachmentKind::File => (IconName::FileText, "Datei", false),
        };
        let preview = previewable.then(|| {
            let (width, height) = preview_size(attachment.width, attachment.height);
            let image = self
                .open
                .active()
                .and_then(|room_id| self.thumbnails.get(room_id, key))
                .and_then(|t| t.image.clone());
            let frame = div()
                .w(px(width))
                .max_w_full()
                .h(px(height))
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius)
                .overflow_hidden()
                .bg(theme.muted);
            match image {
                Some(image) => frame.child(img(image).size_full().rounded(radius)),
                None => frame.child(Icon::new(icon).with_size(px(24.)).text_color(muted)),
            }
        });
        let details = match attachment.size {
            Some(size) => format!("{kind} · {}", file_size(size)),
            None => kind.to_owned(),
        };
        let (save_key, name) = (key.to_owned(), attachment.filename.clone());

        div()
            .flex()
            .flex_col()
            .items_start()
            .gap_1p5()
            .py_1()
            .children(preview)
            .child(
                div()
                    .w(px(320.))
                    .max_w_full()
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_2()
                    .rounded(radius)
                    .border_1()
                    .border_color(border)
                    .bg(theme.popover)
                    .child(
                        div()
                            .flex_none()
                            .size(px(36.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .bg(theme.primary.opacity(0.14))
                            .child(Icon::new(icon).with_size(px(18.)).text_color(theme.primary)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(TEXT_LABEL)
                                    .line_height(px(18.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(attachment.filename.clone()),
                            )
                            .child(
                                div()
                                    .text_size(TEXT_CAPTION)
                                    .line_height(px(16.))
                                    .text_color(muted)
                                    .child(details),
                            ),
                    )
                    .child(
                        icon_button(
                            SharedString::from(format!("save-{key}")),
                            IconName::Download,
                            "Speichern unter…",
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.save_attachment(save_key.clone(), &name, cx);
                        })),
                    ),
            )
    }

    fn save_attachment(&mut self, key: String, filename: &str, cx: &mut Context<Self>) {
        let Some(room_id) = self.open.active().map(str::to_owned) else {
            return;
        };
        let directory = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(|home| PathBuf::from(home).join("Downloads"))
            .unwrap_or_default();
        let choice = cx.prompt_for_new_path(&directory, Some(safe_file_name(filename)));
        cx.spawn(async move |view, cx| {
            let result = choice.await;
            let _ = view.update(cx, |this, cx| match result {
                Ok(Ok(Some(path))) => (this.send)(Command::SaveAttachment { room_id, key, path }),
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

    pub(crate) fn pick_files(&mut self, cx: &mut Context<Self>) {
        let Some(room_id) = self.open.active().map(str::to_owned) else {
            return;
        };
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Senden".into()),
        });
        cx.spawn(async move |view, cx| {
            let result = choice.await;
            let _ = view.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => {
                    for path in paths {
                        (this.send)(Command::SendFile {
                            room_id: room_id.clone(),
                            path,
                        });
                    }
                }
                Ok(Err(error)) => {
                    this.error = Some(format!("Dateidialog: {error}").into());
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::{preview_size, safe_file_name};

    #[test]
    fn file_names_cannot_leave_the_directory() {
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name("C:\\x\\start.bat"), "start.bat");
        assert_eq!(safe_file_name(".."), "Anhang");
    }

    #[test]
    fn previews_keep_aspect_and_stay_in_bounds() {
        assert_eq!(preview_size(Some(720), Some(240)), (360., 120.));
        assert_eq!(preview_size(Some(100), Some(80)), (100., 80.));
        assert_eq!(preview_size(Some(u32::MAX), Some(1)), (360., 48.));
    }
}
