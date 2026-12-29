//! Gestaltungssystem: Farben, Schrift und Symbole.
//!
//! Die Farbwerte stehen als Daten in `themes.rs`.

use std::{borrow::Cow, rc::Rc};

use gpui_kit::assets::Assets;
use gpui_kit::component::{Theme, ThemeConfig, ThemeConfigColors, ThemeMode};
use gpui_kit::*;

use crate::{
    format,
    themes::{self, DARK_TONES, LIGHT_TONES, Palette},
};

/// Schriftgrade samt Zeilenhöhe. Andere kommen in den Ansichten nicht vor.
pub(crate) const TEXT_CAPTION: (Pixels, Pixels) = (px(12.), px(17.));
pub(crate) const TEXT_SMALL: (Pixels, Pixels) = (px(13.), px(18.));
pub(crate) const TEXT_BODY: (Pixels, Pixels) = (px(15.), px(21.));
pub(crate) const TEXT_HEAD: (Pixels, Pixels) = (px(16.), px(21.));
pub(crate) const TEXT_TITLE: (Pixels, Pixels) = (px(20.), px(28.));
pub(crate) const TEXT_DISPLAY: (Pixels, Pixels) = (px(26.), px(34.));

/// Setzt Schriftgrad und Zeilenhöhe gemeinsam.
pub(crate) trait TypeScale: Styled + Sized {
    fn type_scale(self, (size, line): (Pixels, Pixels)) -> Self {
        self.text_size(size).line_height(line)
    }
}

impl<T: Styled> TypeScale for T {}

pub(crate) const HEADER_HEIGHT: Pixels = px(64.);
/// Abstand der Bereiche zum Fenster und zueinander.
pub(crate) const PANEL_GAP: Pixels = px(8.);
/// Zeilen, Symbolknöpfe und Formularfelder.
pub(crate) const RADIUS: Pixels = px(12.);
/// Bereiche, Bubbles und Dialoge.
pub(crate) const RADIUS_LARGE: Pixels = px(18.);
/// An der Klebekante einer Gruppe.
pub(crate) const RADIUS_JOINT: Pixels = px(5.);

pub(crate) const FONT: &str = "Figtree";
pub(crate) const MONO_FONT: &str = "DM Mono";
/// Freistehende Emojis. Unter Linux findet GPUI für normale Schrift oft zuerst
/// die einfarbigen Zeichen von DejaVu Sans, für halbfette dagegen die farbigen.
pub(crate) const EMOJI_WEIGHT: FontWeight = FontWeight::SEMIBOLD;
/// Figtree gibt es nur als variable Schrift, und unter Linux zeichnet GPUI davon
/// immer den Grundschnitt. Die Schnitte sind daraus fest abgeleitet
/// (Achse `wght` auf 400 bis 700) und verhalten sich überall gleich.
const FONTS: [&[u8]; 8] = [
    include_bytes!("../assets/fonts/Figtree-Regular.ttf"),
    include_bytes!("../assets/fonts/Figtree-Medium.ttf"),
    include_bytes!("../assets/fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
    // Für kursive Stellen in Nachrichten.
    include_bytes!("../assets/fonts/Figtree-Italic.ttf"),
    include_bytes!("../assets/fonts/Figtree-BoldItalic.ttf"),
    include_bytes!("../assets/fonts/DMMono-Regular.ttf"),
    include_bytes!("../assets/fonts/DMMono-Medium.ttf"),
];

/// Lädt die eingebetteten Schriften, einmal beim Start.
pub(crate) fn install_fonts(cx: &App) {
    let fonts = FONTS.into_iter().map(Cow::Borrowed).collect();
    // Mit der Systemschrift bleibt die App benutzbar.
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("Schriften nicht geladen: {error:#}");
    }
}

/// Farben des aktiven Schemas, fertig zum Zeichnen.
#[derive(Clone, Copy)]
pub(crate) struct Colors {
    pub dark: bool,
    pub chat: Hsla,
    pub panel: Hsla,
    pub incoming: Hsla,
    pub out: Hsla,
    pub quote_out: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub meta_out: Hsla,
    pub line: Hsla,
    pub edge: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub field: Hsla,
    pub primary: Hsla,
    pub primary_hover: Hsla,
    pub on_primary: Hsla,
    pub signal: Hsla,
    pub on_signal: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    /// Abdunklung hinter Dialogen.
    pub scrim: Hsla,
}

impl Global for Colors {}

impl From<&Palette> for Colors {
    fn from(p: &Palette) -> Self {
        let color = |value: u32| -> Hsla { rgb(value).into() };
        Self {
            dark: p.dark,
            chat: color(p.chat),
            panel: color(p.panel),
            incoming: color(p.incoming),
            out: color(p.out),
            quote_out: color(p.quote_out),
            text: color(p.text),
            muted: color(p.muted),
            meta_out: color(p.meta_out),
            line: color(p.line),
            edge: color(p.edge),
            hover: color(p.hover),
            active: color(p.active),
            field: color(p.field),
            primary: color(p.primary),
            primary_hover: color(p.primary_hover),
            on_primary: color(p.on_primary),
            signal: color(p.signal),
            on_signal: color(p.on_signal),
            danger: color(p.danger),
            danger_soft: color(p.danger_soft),
            scrim: if p.dark {
                rgba(0x0000009E).into()
            } else {
                rgba(0x11141A70).into()
            },
        }
    }
}

impl Colors {
    /// Schatten von Menüs und Dialogen.
    pub fn pop(&self) -> Vec<BoxShadow> {
        let (y, blur, color) = if self.dark {
            (12., 34., rgba(0x0000008C))
        } else {
            (10., 30., rgba(0x11141A2E))
        };
        vec![BoxShadow {
            color: color.into(),
            offset: point(px(0.), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.),
            inset: false,
        }]
    }

    /// Fokusrahmen um Eingabefelder; außerhalb des Felds, damit nichts springt.
    pub fn focus_ring(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: self.text,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(2.),
            inset: false,
        }]
    }
}

/// Farbe als `#rrggbb`, etwa für HTML.
pub(crate) fn hex(color: Hsla) -> String {
    let color = color.to_rgb();
    let byte = |channel: f32| (channel * 255.).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(color.r),
        byte(color.g),
        byte(color.b)
    )
}

pub(crate) fn colors(cx: &App) -> Colors {
    *cx.global::<Colors>()
}

/// Übersetzt die Token für die Bausteine aus `gpui-component`.
fn component_theme(p: &Palette) -> ThemeConfig {
    let hex = |value: u32| Some(SharedString::from(format!("#{value:06X}")));
    let faded =
        |value: u32, alpha: u8| Some(SharedString::from(format!("#{value:06X}{alpha:02X}")));
    let mut c = ThemeConfigColors::default();
    c.background = hex(p.chat);
    c.foreground = hex(p.text);
    c.muted = hex(p.field);
    c.muted_foreground = hex(p.muted);
    c.border = hex(p.line);
    c.window_border = hex(p.line);
    c.input = hex(p.edge);
    c.ring = hex(p.text);
    c.caret = hex(p.signal);
    c.selection = faded(p.signal, 0x4D);
    c.accent = hex(p.active);
    c.accent_foreground = hex(p.text);
    c.popover = hex(p.panel);
    c.popover_foreground = hex(p.text);
    c.primary = hex(p.primary);
    c.primary_hover = hex(p.primary_hover);
    c.primary_active = hex(p.primary_hover);
    c.primary_foreground = hex(p.on_primary);
    c.secondary = hex(p.panel);
    c.secondary_hover = hex(p.hover);
    c.secondary_active = hex(p.active);
    c.secondary_foreground = hex(p.text);
    c.link = hex(p.signal);
    c.link_hover = hex(p.signal);
    c.link_active = hex(p.signal);
    c.danger = hex(p.danger);
    c.danger_hover = hex(p.danger);
    c.danger_active = hex(p.danger);
    c.danger_foreground = hex(p.panel);
    c.scrollbar = faded(p.chat, 0);
    c.scrollbar_thumb = faded(p.edge, 0x66);
    c.scrollbar_thumb_hover = hex(p.edge);

    let mut config = ThemeConfig::default();
    config.name = "rmc".into();
    config.mode = if p.dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    config.font_size = Some(16.);
    config.font_family = Some(FONT.into());
    config.mono_font_family = Some(MONO_FONT.into());
    config.radius = Some(12);
    config.radius_lg = Some(18);
    config.shadow = Some(false);
    config.colors = c;
    config
}

/// Aktiviert ein Farbschema in allen Fenstern.
pub(crate) fn apply(theme_id: &str, dark: bool, cx: &mut App) {
    let theme = themes::find(theme_id);
    let palette = if dark { &theme.dark } else { &theme.light };
    cx.set_global(Colors::from(palette));
    let config = Rc::new(component_theme(palette));
    let global = Theme::global_mut(cx);
    let mode = config.mode;
    if dark {
        global.dark_theme = config;
    } else {
        global.light_theme = config;
    }
    Theme::change(mode, None, cx);
}

/// Farbpaar einer Person oder eines Raums: Schrift und Fläche.
#[derive(Clone, Copy)]
pub(crate) struct Tone {
    pub ink: Hsla,
    pub fill: Hsla,
}

/// Stabiler Farbton je Raum oder Person.
pub(crate) fn tone(id: &str, cx: &App) -> Tone {
    let tones = if colors(cx).dark {
        &DARK_TONES
    } else {
        &LIGHT_TONES
    };
    let (fill, ink) = tones[format::bucket(id, tones.len())];
    Tone {
        ink: rgb(ink).into(),
        fill: rgb(fill).into(),
    }
}

/// Symbole des Entwurfs; jede Datei wird in die Programmdatei eingebettet.
macro_rules! glyphs {
    ($($name:ident => $file:literal),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub(crate) enum Glyph { $($name),* }

        impl Glyph {
            pub fn path(self) -> &'static str {
                match self { $(Self::$name => concat!("rmc/", $file, ".svg")),* }
            }
        }

        fn glyph_data(path: &str) -> Option<&'static [u8]> {
            match path {
                $(concat!("rmc/", $file, ".svg") => {
                    Some(include_bytes!(concat!("../assets/icons/", $file, ".svg")))
                })*
                _ => None,
            }
        }
    };
}

glyphs! {
    Audio => "audio",
    Back => "back",
    Chat => "chat",
    Check => "check",
    Chevron => "chevron",
    Clock => "clock",
    Close => "close",
    Download => "download",
    Edit => "edit",
    File => "file",
    Image => "image",
    List => "list",
    Lock => "lock",
    LockOpen => "lock-open",
    LogoBack => "logo-back",
    LogoEdge => "logo-edge",
    LogoFront => "logo-front",
    More => "more",
    Plus => "plus",
    React => "react",
    Reply => "reply",
    Search => "search",
    SearchField => "search-field",
    Send => "send",
    Settings => "settings",
    Shield => "shield",
    Star => "star",
    Trash => "trash",
    Video => "video",
    Warn => "warn",
    Widgets => "widgets",
}

/// Eigene Symbole, sonst die der Komponenten.
pub(crate) struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match glyph_data(path) {
            Some(bytes) => Ok(Some(Cow::Borrowed(bytes))),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Assets.list(path)
    }
}
