//! Die eingebettete Webseite eines Widgets.
//!
//! Die Seite läuft ohne umgebenden Rahmen. Die Widget-API spricht per
//! `postMessage` mit ihrem Elternfenster, hier also mit sich selbst: Ein Skript
//! fängt ab, was für den Client bestimmt ist, und gibt es an Rust weiter.
//!
//! Eingebettet wird nur unter Windows (WebView2). Anderswo bräuchte es GTK und
//! X11; dort öffnet die Oberfläche das Widget im Browser.

use std::path::Path;

use gpui_kit::*;
use tokio::sync::mpsc::UnboundedSender;

/// Meldung der Seite.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum PageEvent {
    /// Fertig geladen.
    Loaded,
    /// JSON der Widget-API.
    Message(String),
}

/// Ob Widgets im Fenster angezeigt werden können.
pub(crate) const EMBEDDED: bool = cfg!(windows);

/// Adresse, unter der der Demo-Betrieb sein eigenes Widget zeigt.
pub(crate) const DEMO_URL: &str = "https://demo.widget.invalid/";

/// Gibt Anfragen der Seite und ihre Antworten an den Client weiter, nicht aber,
/// was der Client selbst geschickt hat.
#[cfg_attr(not(windows), allow(dead_code))]
const BRIDGE: &str = include_str!("../assets/widget-bridge.js");

#[cfg(windows)]
pub(crate) use embedded::Page;
#[cfg(not(windows))]
pub(crate) use external::Page;

#[cfg(windows)]
mod embedded {
    use std::borrow::Cow;

    use gpui_webview::WebView;
    use wry::{PageLoadEvent, WebContext, WebViewBuilder, http};

    use super::*;

    const DEMO_PAGE: &[u8] = include_bytes!("../assets/demo-widget.html");

    pub(crate) struct Page {
        view: Entity<WebView>,
        origin: String,
        /// Gehört zur Ansicht und muss so lange leben wie sie.
        _context: Box<WebContext>,
    }

    fn origin(url: &str) -> Option<String> {
        url::Url::parse(url)
            .ok()
            .map(|url| url.origin().ascii_serialization())
    }

    impl Page {
        pub fn open(
            url: &str,
            data_dir: &Path,
            events: UnboundedSender<PageEvent>,
            window: &mut Window,
            cx: &mut App,
        ) -> Result<Self, String> {
            let demo = url == DEMO_URL;
            // WebView2 liefert eigene Protokolle unter `http://<name>.localhost` aus.
            let url = if demo {
                "http://rmcdemo.localhost/"
            } else {
                url
            };
            let expected = origin(url).ok_or("Ungültige Adresse")?;
            let mut context = Box::new(WebContext::new(Some(data_dir.to_owned())));
            let mut builder = WebViewBuilder::new_with_web_context(&mut context)
                .with_url(url)
                .with_initialization_script(BRIDGE)
                .with_ipc_handler({
                    let events = events.clone();
                    let expected = expected.clone();
                    move |request: http::Request<String>| {
                        // Nur die Seite des Widgets selbst darf sprechen.
                        if origin(&request.uri().to_string()).as_ref() == Some(&expected) {
                            let _ = events.send(PageEvent::Message(request.into_body()));
                        }
                    }
                })
                .with_on_page_load_handler(move |event, _| {
                    if matches!(event, PageLoadEvent::Finished) {
                        let _ = events.send(PageEvent::Loaded);
                    }
                })
                .with_navigation_handler(move |url| {
                    url == "about:blank" || demo || rmc_core::check_widget_url(&url).is_ok()
                });
            if demo {
                builder = builder.with_custom_protocol("rmcdemo".into(), |_, _| {
                    http::Response::builder()
                        .header("Content-Type", "text/html; charset=utf-8")
                        .body(Cow::Borrowed(DEMO_PAGE))
                        .expect("feste Antwort")
                });
            }
            let view = WebView::build(builder, window, cx).map_err(|error| {
                format!("Widget-Fenster nicht geöffnet. Ist die WebView2-Laufzeit installiert? ({error})")
            })?;
            Ok(Self {
                view: cx.new(|_| view),
                origin: expected,
                _context: context,
            })
        }

        /// Schickt JSON an die Seite. Ist sie inzwischen woanders, verwirft der
        /// Browser es.
        pub fn deliver(&self, message: &str, cx: &App) {
            let target = serde_json::Value::from(self.origin.as_str());
            let script = format!("window.postMessage({message}, {target});");
            let _ = self.view.read(cx).raw().evaluate_script(&script);
        }

        /// Die Ansicht liegt über allem, was GPUI zeichnet, und muss deshalb
        /// unter Dialogen ausgeblendet werden.
        pub fn set_visible(&self, visible: bool, cx: &mut App) {
            self.view.update(cx, |view, _| {
                if view.visible() != visible {
                    let _ = view.set_visible(visible);
                }
            });
        }

        pub fn element(&self) -> AnyElement {
            self.view.clone().into_any_element()
        }
    }
}

#[cfg(not(windows))]
mod external {
    use super::*;

    /// Platzhalter: hier gibt es keine eingebettete Ansicht.
    pub(crate) struct Page;

    impl Page {
        pub fn open(
            _url: &str,
            _data_dir: &Path,
            _events: UnboundedSender<PageEvent>,
            _window: &mut Window,
            _cx: &mut App,
        ) -> Result<Self, String> {
            Err("Eingebettete Widgets gibt es bisher nur unter Windows.".into())
        }

        pub fn deliver(&self, _message: &str, _cx: &App) {}

        pub fn set_visible(&self, _visible: bool, _cx: &mut App) {}

        pub fn element(&self) -> AnyElement {
            Empty.into_any_element()
        }
    }
}
