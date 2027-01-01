//! Der Text einer Nachricht: formatiert, wenn die Nachricht HTML mitbringt.

use std::{borrow::Cow, collections::HashSet, time::Duration};

use gpui_kit::base::SelectableText;
use gpui_kit::component::text::{TextView, TextViewStyle};
use gpui_kit::*;
use rmc_core::{
    MentionMarks, Message, SPOILER_LINK, display_html, has_inline_code, is_safe_link, plain_html,
};

use crate::attachments::without_kind;
use crate::theme::{
    FONT, RADIUS, TEXT_BODY, TEXT_CAPTION, TEXT_SMALL, TypeScale as _, colors, hex,
};

/// So lange bestätigt der Knopf am Codeblock das Kopieren.
const COPIED_DURATION: Duration = Duration::from_secs(2);
/// Nachrichten, deren Spoiler aufgedeckt wurden.
#[derive(Default)]
struct RevealedSpoilers(HashSet<SharedString>);

impl Global for RevealedSpoilers {}

pub(crate) fn render(key: &SharedString, message: &Message, cx: &App) -> AnyElement {
    let c = colors(cx);
    let names = &message.mention_names;
    let body = match message.attachment {
        Some(_) => without_kind(&message.body),
        None => &message.body,
    };
    let html = match &message.formatted {
        Some(html) => Cow::Borrowed(html.as_str()),
        // Reiner Text wird nie als Markdown gedeutet.
        None if names.find(body).is_empty() => {
            return SelectableText::new(key.clone(), body.to_owned())
                .in_paint_order()
                .into_any_element();
        }
        // Pillen im Text kann nur die Textansicht.
        None => Cow::Owned(plain_html(body)),
    };
    let revealed = cx
        .try_global::<RevealedSpoilers>()
        .is_some_and(|spoilers| spoilers.0.contains(key));
    let spoiler_key = key.clone();
    // Pillen nutzen die Gestaltung von Code im Text. Kommt solcher Code selbst
    // vor, behält er sie, und Namen bekommen eine eckige Fläche.
    let as_code = !has_inline_code(&html);
    let marks = MentionMarks {
        names,
        me: &hex(c.signal),
        other: &hex(if message.is_own { c.quote_out } else { c.field }),
        as_code,
    };
    // Oben ist Platz für Sprache und Kopierknopf, auch bei kurzem Code.
    let code_block = StyleRefinement::default()
        .pt(px(42.))
        .min_w(px(190.))
        .rounded(RADIUS);
    let mut view = TextView::html(key.clone(), display_html(&html, revealed, &marks))
        .style(TextViewStyle::default().code_block(code_block))
        .code_block_actions(|block, window, cx| {
            code_actions(block.lang(), block.code(), window, cx)
        })
        .on_link_click(move |url, _, window, cx| {
            if url.as_ref() == SPOILER_LINK {
                cx.default_global::<RevealedSpoilers>()
                    .0
                    .insert(spoiler_key.clone());
                window.refresh();
            } else if is_safe_link(url) {
                cx.open_url(url);
            }
        });
    if as_code {
        view = view.inline_code_style(
            StyleRefinement::default()
                .font_family(FONT)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(TEXT_BODY.0)
                .px(px(7.))
                .py(px(1.))
                .rounded(px(11.)),
        );
    }
    view.into_any_element()
}

/// Sprache und Kopierknopf in der Ecke eines Codeblocks.
fn code_actions(
    language: Option<SharedString>,
    code: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let c = colors(cx);
    let copied = window.use_keyed_state("copied", cx, |_, _| false);
    let label = if *copied.read(cx) {
        "Kopiert"
    } else {
        "Kopieren"
    };
    let language = language
        .filter(|language| !language.is_empty())
        .map(|language| {
            div()
                .type_scale(TEXT_CAPTION)
                .text_color(c.muted)
                .child(language)
        });
    div()
        .flex()
        .items_center()
        .gap_2()
        .font_family(FONT)
        .children(language)
        .child(
            div()
                .id("copy-code")
                .role(Role::Button)
                .aria_label("Code kopieren")
                .h(px(26.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(px(13.))
                .bg(c.panel)
                .type_scale(TEXT_SMALL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text)
                .cursor_pointer()
                .hover(move |button| button.bg(c.hover))
                .child(label)
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(raw_code(&code).to_owned()));
                    copied.update(cx, |copied, cx| {
                        *copied = true;
                        cx.notify();
                        cx.spawn(async move |copied, cx| {
                            cx.background_executor().timer(COPIED_DURATION).await;
                            let _ = copied.update(cx, |copied, cx| {
                                *copied = false;
                                cx.notify();
                            });
                        })
                        .detach();
                    });
                }),
        )
}

/// Der abschließende Zeilenumbruch gehört zum HTML, nicht zum Code.
fn raw_code(code: &str) -> &str {
    code.strip_suffix('\n').unwrap_or(code)
}

#[cfg(test)]
mod tests {
    // Kein Glob: `gpui_kit::*` würde `#[test]` überdecken.
    use super::raw_code;

    #[test]
    fn copied_code_keeps_everything_but_the_last_line_break() {
        assert_eq!(raw_code("  a\n\n    b\n"), "  a\n\n    b");
        assert_eq!(raw_code("a"), "a");
    }
}
