//! Farbschemata als Daten.
//!
//! Ein neues Schema braucht nur einen Eintrag in [`THEMES`]. Alles, was nicht
//! abweicht, übernimmt es mit `..LIGHT` bzw. `..DARK` aus dem Entwurf. Der Test
//! unten prüft die Lesbarkeit aller Schemata.

/// Farbtoken des Entwurfs, je Token ein `0xRRGGBB`.
#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub dark: bool,
    /// Durchgehende Grundfläche des Fensters.
    pub chat: u32,
    /// Dialog, Menü, Kachel „Alle Räume“.
    pub panel: u32,
    /// Empfangene Bubble, Eingabe- und Suchfeld.
    pub incoming: u32,
    /// Eigene Bubble.
    pub out: u32,
    /// Zitat in eigener Bubble, Suchtreffer.
    pub quote_out: u32,
    /// Text und Fokusrahmen.
    pub text: u32,
    /// Vorschau, Zeit, Symbole.
    pub muted: u32,
    /// Zeit in eigener Bubble.
    pub meta_out: u32,
    /// Rahmen der Bereiche, Linie unter der Kopfzeile.
    pub line: u32,
    /// Rahmen von Feldern und Zweitknöpfen.
    pub edge: u32,
    /// Zeile unter dem Mauszeiger.
    pub hover: u32,
    /// Gewählter Raum, gewählter Filter.
    pub active: u32,
    /// Zitat, Schlüsselfeld.
    pub field: u32,
    /// Hauptknopf, aktiver Schalter.
    pub primary: u32,
    pub primary_hover: u32,
    pub on_primary: u32,
    /// Nur für Neues: Ungelesen, Erwähnung, „Neu“.
    pub signal: u32,
    pub on_signal: u32,
    /// Fehler, endgültige Aktionen.
    pub danger: u32,
    /// Fläche der Offline-Zeile.
    pub danger_soft: u32,
}

pub(crate) struct ThemeDef {
    /// Steht so in den gespeicherten Einstellungen und bleibt deshalb stabil.
    pub id: &'static str,
    pub name: &'static str,
    pub light: Palette,
    pub dark: Palette,
}

const LIGHT: Palette = Palette {
    dark: false,
    chat: 0xF2F3F6,
    panel: 0xFFFFFF,
    incoming: 0xFFFFFF,
    out: 0xD3F0DF,
    quote_out: 0xBDE2CD,
    text: 0x17191D,
    muted: 0x59606B,
    meta_out: 0x3A6151,
    line: 0xD3D7DF,
    edge: 0x7F8692,
    hover: 0xE9EBF0,
    active: 0xE0E3E9,
    field: 0xEDEFF2,
    primary: 0x17191D,
    primary_hover: 0x343841,
    on_primary: 0xFFFFFF,
    signal: 0x0A7452,
    on_signal: 0xFFFFFF,
    danger: 0xB3261E,
    danger_soft: 0xFBE6E3,
};

const DARK: Palette = Palette {
    dark: true,
    chat: 0x0F1012,
    panel: 0x16181B,
    incoming: 0x212428,
    out: 0x174637,
    quote_out: 0x235848,
    text: 0xECEEF1,
    muted: 0xA1A7B1,
    meta_out: 0xB8D8CA,
    line: 0x30343A,
    edge: 0x737983,
    hover: 0x1D2023,
    active: 0x282B30,
    field: 0x2C3035,
    primary: 0xECEEF1,
    primary_hover: 0xFFFFFF,
    on_primary: 0x15171A,
    signal: 0x4CCB9A,
    on_signal: 0x06241A,
    danger: 0xFFB1A8,
    danger_soft: 0x43211E,
};

/// Alle wählbaren Schemata; das erste ist der Standard.
pub(crate) const THEMES: &[ThemeDef] = &[
    ThemeDef {
        id: "standard",
        name: "Minze",
        light: LIGHT,
        dark: DARK,
    },
    ThemeDef {
        id: "ozean",
        name: "Ozean",
        light: Palette {
            chat: 0xEEF3F8,
            out: 0xCFE3F8,
            quote_out: 0xB8D5F1,
            meta_out: 0x34557A,
            line: 0xCCD6E1,
            hover: 0xE4EBF3,
            active: 0xD8E2ED,
            field: 0xE9EFF5,
            muted: 0x545F6D,
            signal: 0x0B5CAD,
            ..LIGHT
        },
        dark: Palette {
            chat: 0x0B1118,
            panel: 0x121A23,
            incoming: 0x1C2631,
            out: 0x173F66,
            quote_out: 0x225280,
            meta_out: 0xB6D0EA,
            line: 0x2C394B,
            hover: 0x17212C,
            active: 0x223040,
            field: 0x273341,
            signal: 0x6DB5F5,
            on_signal: 0x05213B,
            ..DARK
        },
    },
    ThemeDef {
        id: "flieder",
        name: "Flieder",
        light: Palette {
            chat: 0xF4F1F8,
            out: 0xE4D9F6,
            quote_out: 0xD5C6EF,
            meta_out: 0x584878,
            line: 0xD5CEE0,
            hover: 0xECE7F3,
            active: 0xE2DBEC,
            field: 0xF0ECF5,
            muted: 0x5C5A6B,
            signal: 0x6B3FB0,
            ..LIGHT
        },
        dark: Palette {
            chat: 0x120F17,
            panel: 0x1A1621,
            incoming: 0x27222F,
            out: 0x3F2E63,
            quote_out: 0x513D7C,
            meta_out: 0xCDBEE8,
            line: 0x383144,
            hover: 0x201B29,
            active: 0x2D2638,
            field: 0x332C3F,
            muted: 0xA8A3B5,
            signal: 0xB99AF5,
            on_signal: 0x1E0D3D,
            ..DARK
        },
    },
    ThemeDef {
        id: "sand",
        name: "Sand",
        light: Palette {
            chat: 0xF6F2EA,
            out: 0xF8E2C2,
            quote_out: 0xF0D2A6,
            meta_out: 0x6B4E22,
            line: 0xD8CFBE,
            hover: 0xEEE8DC,
            active: 0xE6DECF,
            field: 0xF2ECE1,
            muted: 0x635C50,
            signal: 0x944700,
            ..LIGHT
        },
        dark: Palette {
            chat: 0x14110C,
            panel: 0x1D1912,
            incoming: 0x2A251C,
            out: 0x553810,
            quote_out: 0x6B4A1B,
            meta_out: 0xE6CDA3,
            line: 0x3E382C,
            hover: 0x221E16,
            active: 0x302A1F,
            field: 0x373126,
            muted: 0xB0A897,
            signal: 0xF0AC55,
            on_signal: 0x2C1800,
            ..DARK
        },
    },
    ThemeDef {
        id: "kontrast",
        name: "Kontrast",
        light: Palette {
            chat: 0xFFFFFF,
            incoming: 0xECEDEF,
            out: 0xC4F0D4,
            quote_out: 0xA3DEB9,
            text: 0x000000,
            muted: 0x3A3F47,
            meta_out: 0x1F4535,
            line: 0x8D939C,
            edge: 0x3A3F47,
            hover: 0xE6E8EB,
            active: 0xD3D6DB,
            field: 0xDCDEE2,
            primary: 0x000000,
            signal: 0x00583C,
            danger: 0x9B1008,
            ..LIGHT
        },
        dark: Palette {
            chat: 0x000000,
            panel: 0x0C0D0E,
            incoming: 0x1E2022,
            out: 0x0B4A33,
            quote_out: 0x105638,
            text: 0xFFFFFF,
            muted: 0xCFD3DA,
            meta_out: 0xE0F5EA,
            line: 0x5A5F66,
            edge: 0xB5BAC2,
            hover: 0x1A1C1E,
            active: 0x33363A,
            field: 0x383B40,
            primary: 0xFFFFFF,
            signal: 0x5FF0B5,
            on_signal: 0x00140C,
            ..DARK
        },
    },
];

/// Unbekannte Namen, etwa aus einer neueren Version, fallen auf den Standard zurück.
pub(crate) fn find(id: &str) -> &'static ThemeDef {
    THEMES
        .iter()
        .find(|theme| theme.id == id)
        .unwrap_or(&THEMES[0])
}

/// Avatarfarben, jeweils Fläche und Schrift. Die Schrift gilt auch für Namen.
pub(crate) const LIGHT_TONES: [(u32, u32); 6] = [
    (0xEBDDF3, 0x6A2F86),
    (0xF6E3C0, 0x754600),
    (0xD9E5FB, 0x23509A),
    (0xCFEAEE, 0x0D5865),
    (0xFADBDC, 0x962F3C),
    (0xE2EACB, 0x47591A),
];
pub(crate) const DARK_TONES: [(u32, u32); 6] = [
    (0x452A54, 0xE3BDF6),
    (0x4A3208, 0xEFC67F),
    (0x1F3763, 0xB0CDFB),
    (0x0F3E49, 0x92D8E4),
    (0x55232A, 0xF7B3B8),
    (0x323E15, 0xC6DA95),
];

/// Kontrastverhältnis nach WCAG.
#[cfg(test)]
pub(crate) fn contrast(a: u32, b: u32) -> f64 {
    let luminance = |color: u32| {
        let channel = |shift: u32| {
            let value = f64::from((color >> shift) & 0xff) / 255.;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_is_readable() {
        for theme in THEMES {
            for p in [theme.light, theme.dark] {
                let name = format!("{} {}", theme.id, if p.dark { "dunkel" } else { "hell" });
                let mut pairs = vec![
                    ("meta_out/out", p.meta_out, p.out),
                    ("meta_out/quote_out", p.meta_out, p.quote_out),
                    ("primary", p.on_primary, p.primary),
                    ("primary_hover", p.on_primary, p.primary_hover),
                    ("signal", p.on_signal, p.signal),
                    ("signal/chat", p.signal, p.chat),
                    ("signal/active", p.signal, p.active),
                    ("danger/chat", p.danger, p.chat),
                    ("danger/panel", p.danger, p.panel),
                    ("danger/out", p.danger, p.out),
                    ("danger/soft", p.danger, p.danger_soft),
                    ("danger-Knopf", p.panel, p.danger),
                ];
                for (what, fill) in [
                    ("chat", p.chat),
                    ("panel", p.panel),
                    ("in", p.incoming),
                    ("hover", p.hover),
                    ("active", p.active),
                    ("field", p.field),
                ] {
                    pairs.push((what, p.muted, fill));
                    pairs.push((what, p.text, fill));
                }
                pairs.push(("text/out", p.text, p.out));
                pairs.push(("text/quote_out", p.text, p.quote_out));
                let tones = if p.dark { DARK_TONES } else { LIGHT_TONES };
                for (fill, ink) in tones {
                    pairs.push(("Avatar", ink, fill));
                    pairs.push(("Name", ink, p.incoming));
                    pairs.push(("Zitatname", ink, p.field));
                    pairs.push(("Zitatname eigen", ink, p.quote_out));
                }
                for (what, ink, fill) in pairs {
                    let ratio = contrast(ink, fill);
                    // Knapp darunter liegt eine Vorgabe des Entwurfs (4,498).
                    assert!(
                        ratio >= 4.49,
                        "{name}: {what} {ink:06X} auf {fill:06X} nur {ratio:.2}"
                    );
                }
                assert!(contrast(p.edge, p.chat) >= 3., "{name}: edge");
                // Der Rahmen der Bereiche soll zu sehen sein, ohne aufzufallen.
                assert!(contrast(p.line, p.chat) >= 1.25, "{name}: line");
            }
        }
    }

    #[test]
    fn ids_are_unique_and_unknown_ids_fall_back() {
        for (index, theme) in THEMES.iter().enumerate() {
            assert!(THEMES[..index].iter().all(|other| other.id != theme.id));
            assert_eq!(find(theme.id).name, theme.name);
        }
        assert_eq!(find("gibt-es-nicht").id, THEMES[0].id);
    }
}
