//! Gestaltungssystem: Farben, Schriftgrade und Symbole.
//!
//! Die Farben stehen in `assets/theme.json`; `title_bar` färbt die Spaces-Leiste.

use std::borrow::Cow;

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, ThemeRegistry};
use gpui_kit::*;

use crate::format;

/// Schriftgrade. Andere Größen kommen in den Ansichten nicht vor.
pub(crate) const TEXT_CAPTION: Pixels = px(12.);
pub(crate) const TEXT_SMALL: Pixels = px(13.);
pub(crate) const TEXT_LABEL: Pixels = px(14.);
pub(crate) const TEXT_BODY: Pixels = px(15.);
pub(crate) const TEXT_TITLE: Pixels = px(17.);
pub(crate) const TEXT_DISPLAY: Pixels = px(24.);

/// Höhe der Kopfzeilen, damit die Trennlinien aller Spalten fluchten.
pub(crate) const HEADER_HEIGHT: Pixels = px(60.);

const THEMES: &str = include_str!("../assets/theme.json");

/// Meldet beide Farbschemata an und aktiviert das gewählte.
pub(crate) fn install(mode: ThemeMode, cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    match registry.load_themes_from_str(THEMES) {
        Ok(()) => {
            let find = |name: &str| registry.themes().get(name).cloned();
            let (dark, light) = (find("RMC Dunkel"), find("RMC Hell"));
            let theme = Theme::global_mut(cx);
            if let Some(dark) = dark {
                theme.dark_theme = dark;
            }
            if let Some(light) = light {
                theme.light_theme = light;
            }
        }
        // Mit den Standardfarben bleibt die App benutzbar.
        Err(error) => eprintln!("Farbschema nicht geladen: {error:#}"),
    }
    Theme::change(mode, None, cx);
}

/// Farbpaar einer Person oder eines Raums: Schrift und Fläche.
#[derive(Clone, Copy)]
pub(crate) struct Tone {
    pub ink: Hsla,
    pub fill: Hsla,
}

/// Abgestimmte Töne je Farbschema, jeweils Schrift auf Fläche.
const DARK_TONES: [(u32, u32); 8] = [
    (0xf0957f, 0x4a2720),
    (0xe2b25b, 0x433313),
    (0xb3c566, 0x343b17),
    (0x6fcb8f, 0x1b3d28),
    (0x57c7c2, 0x153c3b),
    (0x7db4f5, 0x1d3554),
    (0xb3a1f5, 0x332b57),
    (0xee92bc, 0x4b2338),
];
const LIGHT_TONES: [(u32, u32); 8] = [
    (0xa63a22, 0xfbdfd7),
    (0x855600, 0xf8e6bf),
    (0x56680a, 0xe6eec0),
    (0x17713a, 0xcdeed9),
    (0x0b6e6b, 0xc8ecea),
    (0x1f5fa8, 0xd6e7fb),
    (0x6146be, 0xe3dcfc),
    (0xa82d68, 0xfbd9e8),
];

/// Stabiler Farbton je Raum oder Person.
pub(crate) fn tone(id: &str, cx: &App) -> Tone {
    let tones = if cx.theme().is_dark() {
        &DARK_TONES
    } else {
        &LIGHT_TONES
    };
    let (ink, fill) = tones[format::bucket(id, tones.len())];
    Tone {
        ink: rgb(ink).into(),
        fill: rgb(fill).into(),
    }
}

// Nur diese Symbole kommen zusätzlich in die Programmdatei.
icon_assets!(
    ExtraIcons,
    [
        Clock,
        Download,
        FaceSlightlySmilingPlus,
        Film,
        Image,
        KeyRound,
        Lock,
        LockOpen,
        LogOut,
        MessageSquareText,
        MessagesSquare,
        MonitorSmartphone,
        Music,
        Paperclip,
        Pencil,
        Reply,
        SearchX,
        SendHorizontal,
        Server,
        ShieldAlert,
        ShieldCheck,
    ]
);

/// Eigene Symbole, sonst die der Komponenten.
pub(crate) struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match ExtraIcons.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        Ok(paths)
    }
}
