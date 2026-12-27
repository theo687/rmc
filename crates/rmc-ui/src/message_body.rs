//! Der Text einer Nachricht: formatiert, wenn die Nachricht HTML mitbringt.

use std::collections::HashSet;

use gpui_kit::base::SelectableText;
use gpui_kit::component::text::TextView;
use gpui_kit::*;
use rmc_core::{Message, SPOILER_LINK, display_html, is_safe_link};

/// Nachrichten, deren Spoiler aufgedeckt wurden.
#[derive(Default)]
struct RevealedSpoilers(HashSet<SharedString>);

impl Global for RevealedSpoilers {}

pub(crate) fn render(key: &SharedString, message: &Message, cx: &App) -> AnyElement {
    let Some(html) = &message.formatted else {
        // Reiner Text wird nie als Markdown gedeutet.
        return SelectableText::new(key.clone(), message.body.clone())
            .in_paint_order()
            .into_any_element();
    };
    let revealed = cx
        .try_global::<RevealedSpoilers>()
        .is_some_and(|spoilers| spoilers.0.contains(key));
    let spoiler_key = key.clone();
    TextView::html(key.clone(), display_html(html, revealed))
        .on_link_click(move |url, _, window, cx| {
            if url.as_ref() == SPOILER_LINK {
                cx.default_global::<RevealedSpoilers>()
                    .0
                    .insert(spoiler_key.clone());
                window.refresh();
            } else if is_safe_link(url) {
                cx.open_url(url);
            }
        })
        .into_any_element()
}
