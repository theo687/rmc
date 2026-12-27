//! Wandelt eingegebenes Markdown beim Senden in `formatted_body` um.
//!
//! Bewusst nicht `text_markdown` aus ruma: Dort gilt `Vec<String>` als HTML,
//! und `<String>` ginge beim Empfänger verloren. Hier wird rohes HTML immer als
//! Text behandelt.

use matrix_sdk::ruma::events::room::message::RoomMessageEventContentWithoutRelation;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};

/// Die zu sendende Nachricht; ohne Formatierung bleibt sie reiner Text.
pub(crate) fn message_content(body: String) -> RoomMessageEventContentWithoutRelation {
    match markdown_html(&body) {
        Some(formatted) => RoomMessageEventContentWithoutRelation::text_html(body, formatted),
        None => RoomMessageEventContentWithoutRelation::text_plain(body),
    }
}

/// HTML zu `source`, falls das Markdown darin etwas verändert.
pub fn markdown_html(source: &str) -> Option<String> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let events: Vec<Event> = Parser::new_ext(source, options)
        .map(|event| match event {
            // Ein Zeilenumbruch im Chat soll einer bleiben.
            Event::SoftBreak => Event::HardBreak,
            Event::Html(text) | Event::InlineHtml(text) => Event::Text(text),
            Event::Start(Tag::HtmlBlock) => Event::Start(Tag::Paragraph),
            Event::End(TagEnd::HtmlBlock) => Event::End(TagEnd::Paragraph),
            other => other,
        })
        .collect();

    // Bleibt beim Lesen genau die Eingabe übrig, gab es nichts zu formatieren.
    let mut plain = String::new();
    let mut paragraphs = 0;
    let mut marked_up = false;
    for event in &events {
        match event {
            Event::Start(Tag::Paragraph) => paragraphs += 1,
            Event::End(TagEnd::Paragraph) => {}
            Event::Text(text) => plain.push_str(text),
            Event::HardBreak => plain.push('\n'),
            _ => marked_up = true,
        }
    }
    if !marked_up && paragraphs <= 1 && plain.trim_end() == source.trim() {
        return None;
    }

    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    let out = out.trim_end();
    // Ein einzelner Absatz braucht keine Hülle.
    let inline = out
        .strip_prefix("<p>")
        .and_then(|rest| rest.strip_suffix("</p>"))
        .filter(|rest| !rest.contains("<p>"));
    Some(inline.unwrap_or(out).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_plain_text_alone() {
        for text in ["Hallo!", "zwei\nZeilen", "a * b = c", "snake_case_name"] {
            assert_eq!(markdown_html(text), None, "{text}");
        }
    }

    #[test]
    fn converts_markdown() {
        assert_eq!(
            markdown_html("**fett** und `code`").as_deref(),
            Some("<strong>fett</strong> und <code>code</code>")
        );
        assert_eq!(
            markdown_html("- a\n- b").as_deref(),
            Some("<ul>\n<li>a</li>\n<li>b</li>\n</ul>")
        );
    }

    #[test]
    fn never_passes_raw_html_through() {
        assert_eq!(markdown_html("nimm Vec<String> hier"), None);
        assert_eq!(
            markdown_html("**Typ** Vec<String>").as_deref(),
            Some("<strong>Typ</strong> Vec&lt;String&gt;")
        );
        let block = markdown_html("<div>\n**x**\n</div>");
        assert!(block.is_none_or(|html| !html.contains("<div>")));
    }
}
