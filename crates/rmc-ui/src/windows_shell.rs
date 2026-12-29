//! Was Windows nicht von selbst an die App anpasst.

use std::{ffi::c_void, path::Path};

use gpui_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND},
        Graphics::Dwm::{
            DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
            DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
        },
    },
    core::BOOL,
};

/// Färbt die Titelleiste nach dem Farbschema der App. GPUI folgt nur dem
/// Hell/Dunkel des Systems.
#[derive(Default)]
pub(crate) struct TitleBar(Option<(WindowAppearance, bool, u32, u32)>);

impl TitleBar {
    pub fn paint(&mut self, window: &Window, dark: bool, caption: Hsla, text: Hsla) {
        // Mit dem System-Erscheinungsbild im Schlüssel: GPUI überschreibt die
        // Leiste, wenn Windows zwischen hell und dunkel wechselt.
        let wanted = (window.appearance(), dark, colorref(caption), colorref(text));
        if self.0 == Some(wanted) {
            return;
        }
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return;
        };
        let hwnd = HWND(handle.hwnd.get() as *mut c_void);
        set(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &BOOL::from(dark));
        // Die genauen Farben kennt erst Windows 11; Windows 10 bleibt beim
        // dunklen oder hellen Standard.
        set(hwnd, DWMWA_CAPTION_COLOR, &COLORREF(wanted.2));
        set(hwnd, DWMWA_TEXT_COLOR, &COLORREF(wanted.3));
        self.0 = Some(wanted);
    }
}

fn set<T>(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE, value: &T) {
    // SAFETY: `value` lebt über den Aufruf hinaus und ist so groß wie angegeben.
    // Ein Fehler heißt nur, dass diese Windows-Version das Attribut nicht kennt.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute,
            std::ptr::from_ref(value).cast(),
            size_of::<T>() as u32,
        )
    };
}

/// Windows erwartet `0x00BBGGRR`.
fn colorref(color: Hsla) -> u32 {
    let color = color.to_rgb();
    let byte = |channel: f32| u32::from((channel * 255.).round() as u8);
    byte(color.r) | byte(color.g) << 8 | byte(color.b) << 16
}

/// Symbol neben dem App-Namen in Benachrichtigungen. Den Namen trägt GPUI ein.
pub(crate) fn register_icon(app_id: &str, data_dir: &Path, png: &[u8]) {
    let icon = data_dir.join("app-icon.png");
    let written = std::fs::create_dir_all(data_dir).and_then(|()| std::fs::write(&icon, png));
    let registered = written.map_err(|error| error.to_string()).and_then(|()| {
        windows_registry::CURRENT_USER
            .create(format!(r"Software\Classes\AppUserModelId\{app_id}"))
            .and_then(|key| key.set_string("IconUri", icon.to_string_lossy().as_ref()))
            .map_err(|error| error.to_string())
    });
    if let Err(error) = registered {
        eprintln!("Symbol für Benachrichtigungen nicht eingetragen: {error}");
    }
}
