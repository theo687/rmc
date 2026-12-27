//! Hintergrund der Unterhaltung: Farbe, Muster oder eigenes Bild.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::*;
use image::{
    DynamicImage, Frame, ImageDecoder as _, ImageFormat, ImageReader, Limits, metadata::Orientation,
};

use crate::{
    app::AppView,
    theme::{Colors, RADIUS_LARGE, colors},
};

/// Einfarbiger Hintergrund mit je einem Wert für helle und dunkle Schemata.
pub(crate) struct Solid {
    /// Steht so in den gespeicherten Einstellungen.
    pub id: &'static str,
    pub name: &'static str,
    light: u32,
    dark: u32,
}

pub(crate) const SOLIDS: &[Solid] = &[
    Solid {
        id: "salbei",
        name: "Salbei",
        light: 0xE4EDE6,
        dark: 0x131C17,
    },
    Solid {
        id: "himmel",
        name: "Himmel",
        light: 0xDFE9F5,
        dark: 0x101A26,
    },
    Solid {
        id: "flieder",
        name: "Flieder",
        light: 0xE9E4F4,
        dark: 0x1A1626,
    },
    Solid {
        id: "rose",
        name: "Rosé",
        light: 0xF4E4E6,
        dark: 0x21151A,
    },
    Solid {
        id: "sand",
        name: "Sand",
        light: 0xF1EADD,
        dark: 0x1D1913,
    },
];

/// Kachel aus `assets/patterns`, gezeichnet in der Textfarbe des Schemas.
pub(crate) struct Pattern {
    pub id: &'static str,
    pub name: &'static str,
    svg: &'static [u8],
    /// Deckkraft in hellen und dunklen Schemata.
    opacity: (f32, f32),
}

pub(crate) const PATTERNS: &[Pattern] = &[
    Pattern {
        id: "kritzel",
        name: "Kritzel",
        svg: include_bytes!("../assets/patterns/kritzel.svg"),
        opacity: (0.075, 0.07),
    },
    Pattern {
        id: "punkte",
        name: "Punkte",
        svg: include_bytes!("../assets/patterns/punkte.svg"),
        opacity: (0.13, 0.12),
    },
    Pattern {
        id: "wellen",
        name: "Wellen",
        svg: include_bytes!("../assets/patterns/wellen.svg"),
        opacity: (0.08, 0.07),
    },
    Pattern {
        id: "kreuze",
        name: "Kreuze",
        svg: include_bytes!("../assets/patterns/kreuze.svg"),
        opacity: (0.13, 0.12),
    },
];

/// Kantenlänge einer Musterkachel.
const TILE: f32 = 240.;

/// Gewählter Hintergrund, gespeichert als `art:name`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Background {
    /// Grundfläche des Farbschemas.
    Plain,
    Solid(&'static str),
    Pattern(&'static str),
    /// Eigene Datei; der Pfad steht getrennt in den Einstellungen.
    Image,
}

impl Background {
    pub fn parse(text: &str) -> Option<Self> {
        match text.split_once(':') {
            None if text == "standard" => Some(Self::Plain),
            None if text == "bild" => Some(Self::Image),
            Some(("farbe", id)) => SOLIDS
                .iter()
                .find(|s| s.id == id)
                .map(|s| Self::Solid(s.id)),
            Some(("muster", id)) => PATTERNS
                .iter()
                .find(|p| p.id == id)
                .map(|p| Self::Pattern(p.id)),
            _ => None,
        }
    }

    pub fn serialize(self) -> String {
        match self {
            Self::Plain => "standard".to_owned(),
            Self::Solid(id) => format!("farbe:{id}"),
            Self::Pattern(id) => format!("muster:{id}"),
            Self::Image => "bild".to_owned(),
        }
    }
}

/// Größte Datei, die als Hintergrund gelesen wird.
const MAX_FILE: u64 = 64 * 1024 * 1024;
/// Größte Kantenlänge der Vorlage und größter Speicher beim Dekodieren.
const MAX_SOURCE_EDGE: u32 = 16_384;
const MAX_DECODE_BYTES: u64 = 384 * 1024 * 1024;
/// Auf diese Kantenlänge wird verkleinert; mehr zeigt kaum ein Fenster.
const MAX_EDGE: u32 = 2_560;

/// Liest und verkleinert ein Bild. Blockiert, deshalb nur im Hintergrund.
fn load_image(path: &Path) -> std::result::Result<DynamicImage, String> {
    let info = fs::metadata(path).map_err(|_| "Die Bilddatei wurde nicht gefunden.".to_owned())?;
    if !info.is_file() {
        return Err("Das ist keine Bilddatei.".into());
    }
    if info.len() > MAX_FILE {
        return Err("Das Bild ist zu groß, höchstens 64 MB sind möglich.".into());
    }
    let broken = |_| "Das Bild lässt sich nicht lesen.".to_owned();
    let mut reader = ImageReader::open(path)
        .and_then(ImageReader::with_guessed_format)
        .map_err(|_| "Die Bilddatei lässt sich nicht öffnen.".to_owned())?;
    if !matches!(
        reader.format(),
        Some(
            ImageFormat::Png
                | ImageFormat::Jpeg
                | ImageFormat::WebP
                | ImageFormat::Gif
                | ImageFormat::Bmp
        )
    ) {
        return Err("Möglich sind PNG, JPEG, WebP, GIF und BMP.".into());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_EDGE);
    limits.max_image_height = Some(MAX_SOURCE_EDGE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(broken)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || width > MAX_SOURCE_EDGE || height > MAX_SOURCE_EDGE {
        return Err("Die Abmessungen des Bildes sind nicht möglich.".into());
    }
    // Nicht jeder Decoder prüft die Grenze selbst.
    if decoder.total_bytes() > MAX_DECODE_BYTES {
        return Err("Das Bild hat zu viele Pixel.".into());
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(broken)?;
    if width.max(height) > MAX_EDGE {
        picture = picture.thumbnail(MAX_EDGE, MAX_EDGE);
    }
    picture.apply_orientation(orientation);
    Ok(picture)
}

/// GPUI erwartet BGRA.
fn render_image(picture: DynamicImage) -> Arc<RenderImage> {
    let mut pixels = picture.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(pixels)]))
}

/// Geladenes eigenes Bild und was dabei schiefging.
#[derive(Default)]
pub(crate) struct Backdrop {
    pub image: Option<Arc<RenderImage>>,
    pub error: Option<SharedString>,
    /// Zählt Ladevorgänge, damit ein älterer keinen neueren überschreibt.
    generation: u64,
}

fn palette_color(light: u32, dark: u32, c: &Colors) -> Hsla {
    rgb(if c.dark { dark } else { light }).into()
}

fn solid_color(id: &str, c: &Colors) -> Hsla {
    SOLIDS
        .iter()
        .find(|solid| solid.id == id)
        .map_or(c.chat, |solid| palette_color(solid.light, solid.dark, c))
}

/// Zeichnet das Muster als wiederholte Kachel; alle Kacheln teilen sich eine
/// Maske im Grafikspeicher.
fn pattern_layer(pattern: &'static Pattern, scale: f32, c: &Colors) -> impl IntoElement {
    let color = c.text.opacity(if c.dark {
        pattern.opacity.1
    } else {
        pattern.opacity.0
    });
    let tile = px(TILE * scale);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let path = SharedString::from(format!("rmc/muster/{}", pattern.id));
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let mut y = bounds.top();
                while y < bounds.bottom() {
                    let mut x = bounds.left();
                    while x < bounds.right() {
                        let area = Bounds::new(point(x, y), size(tile, tile));
                        // Ohne Muster bleibt die Grundfläche, das genügt.
                        let _ = window.paint_svg(
                            area,
                            path.clone(),
                            Some(pattern.svg),
                            TransformationMatrix::unit(),
                            color,
                            cx,
                        );
                        x += tile;
                    }
                    y += tile;
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// Vorschau in den Einstellungen; dieselben Bausteine wie im Chat.
pub(crate) fn preview(background: Background, image: Option<Arc<RenderImage>>, cx: &App) -> Div {
    let c = colors(cx);
    let base = div().size_full().relative().overflow_hidden();
    match background {
        Background::Plain => base.bg(c.chat),
        Background::Solid(id) => base.bg(solid_color(id, &c)),
        Background::Pattern(id) => {
            base.bg(c.chat)
                .children(PATTERNS.iter().find(|p| p.id == id).map(|pattern| {
                    // Kleiner, aber kräftiger, sonst ist die Vorschau leer.
                    pattern_layer(pattern, 0.4, &c)
                }))
        }
        Background::Image => base.bg(c.active).children(image.map(|image| {
            img(image)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded(px(10.))
        })),
    }
}

impl AppView {
    /// Was tatsächlich gezeichnet wird: ohne ladbares Bild die Grundfläche.
    pub(crate) fn background(&self) -> Background {
        match self.settings.background {
            Background::Image if self.backdrop.image.is_none() => Background::Plain,
            background => background,
        }
    }

    /// Farbe direkt hinter den Nachrichten, etwa für Verläufe an den Kanten.
    pub(crate) fn backdrop_color(&self, cx: &App) -> Hsla {
        let c = colors(cx);
        match self.background() {
            Background::Solid(id) => solid_color(id, &c),
            _ => c.chat,
        }
    }

    /// Auf Bildern brauchen freistehende Texte eine eigene Fläche.
    pub(crate) fn has_image_backdrop(&self) -> bool {
        self.background() == Background::Image
    }

    /// Fläche hinter Verlauf und Eingabefeld. Beim Standard ist nichts zu
    /// zeichnen, dann bleibt das Fenster eine durchgehende Fläche.
    pub(crate) fn backdrop_layer(&self, cx: &App) -> Option<Div> {
        let c = colors(cx);
        let layer = div()
            .absolute()
            .inset_0()
            .rounded_tl(RADIUS_LARGE)
            .bg(self.backdrop_color(cx));
        match self.background() {
            Background::Plain => None,
            Background::Solid(_) => Some(layer),
            Background::Pattern(id) => {
                let pattern = PATTERNS.iter().find(|p| p.id == id)?;
                Some(layer.child(pattern_layer(pattern, 1., &c)))
            }
            Background::Image => {
                let image = self.backdrop.image.clone()?;
                // Ein Schleier in der Grundfarbe nimmt dem Bild die Härte.
                let veil = c.chat.opacity(if c.dark { 0.35 } else { 0.15 });
                Some(
                    layer
                        .child(
                            img(image)
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .rounded_tl(RADIUS_LARGE),
                        )
                        .child(div().absolute().inset_0().rounded_tl(RADIUS_LARGE).bg(veil)),
                )
            }
        }
    }

    /// Lädt das eigene Bild neu oder gibt es frei, wenn es nicht gewählt ist.
    pub(crate) fn reload_backdrop(&mut self, cx: &mut Context<Self>) {
        self.backdrop.generation += 1;
        self.backdrop.error = None;
        let path = match &self.settings.background_image {
            Some(path) if self.settings.background == Background::Image => path.clone(),
            _ => {
                self.replace_backdrop(None, cx);
                return;
            }
        };
        let generation = self.backdrop.generation;
        cx.spawn(async move |view, cx| {
            let loaded = cx
                .background_spawn(async move { load_image(&path).map(render_image) })
                .await;
            let _ = view.update(cx, |this, cx| {
                if this.backdrop.generation != generation {
                    return;
                }
                match loaded {
                    Ok(image) => this.replace_backdrop(Some(image), cx),
                    Err(error) => {
                        this.replace_backdrop(None, cx);
                        this.backdrop.error = Some(error.into());
                    }
                }
            });
        })
        .detach();
    }

    fn replace_backdrop(&mut self, image: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        if let Some(old) = std::mem::replace(&mut self.backdrop.image, image) {
            cx.drop_image(old, None);
        }
        cx.notify();
    }

    /// Dateidialog für ein eigenes Bild.
    pub(crate) fn pick_backdrop(&mut self, cx: &mut Context<Self>) {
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
                        this.use_backdrop_file(path, cx);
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

    fn use_backdrop_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let mut settings = self.settings.clone();
        settings.background = Background::Image;
        settings.background_image = Some(path);
        self.change_settings(settings, cx);
        // Auch bei gleichem Pfad: die Datei kann sich geändert haben.
        self.reload_backdrop(cx);
    }
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::{Background, MAX_EDGE, PATTERNS, SOLIDS, load_image};
    use crate::themes::{THEMES, contrast};
    use std::{fs, path::PathBuf};

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("rmc-test-{}-{name}", std::process::id()))
    }

    #[test]
    fn choices_survive_saving() {
        let mut all = vec![Background::Plain, Background::Image];
        all.extend(SOLIDS.iter().map(|s| Background::Solid(s.id)));
        all.extend(PATTERNS.iter().map(|p| Background::Pattern(p.id)));
        for background in all {
            assert_eq!(Background::parse(&background.serialize()), Some(background));
        }
        assert_eq!(Background::parse("farbe:unbekannt"), None);
        assert_eq!(Background::parse(""), None);
    }

    #[test]
    fn labels_stay_readable_on_every_solid() {
        for theme in THEMES {
            for solid in SOLIDS {
                for (palette, fill) in [(theme.light, solid.light), (theme.dark, solid.dark)] {
                    for ink in [palette.muted, palette.signal] {
                        let ratio = contrast(ink, fill);
                        assert!(ratio >= 4.5, "{} auf {}: {ratio:.2}", theme.id, solid.id);
                    }
                }
            }
        }
    }

    #[test]
    fn missing_and_broken_files_are_reported() {
        assert!(load_image(&temp("fehlt.png")).is_err());
        assert!(load_image(&std::env::temp_dir()).is_err());
        let path = temp("kaputt.png");
        fs::write(&path, b"\x89PNG\r\n\x1a\nkaputt").unwrap();
        assert!(load_image(&path).is_err());
        fs::write(&path, b"<svg/>").unwrap();
        assert!(load_image(&path).is_err());
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn large_images_are_scaled_down() {
        let path = temp("gross.png");
        image::RgbImage::new(MAX_EDGE * 2, 10).save(&path).unwrap();
        let picture = load_image(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(picture.width(), MAX_EDGE);
    }
}
