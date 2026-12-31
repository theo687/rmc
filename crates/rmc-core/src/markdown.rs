//! Wandelt eingegebenes Markdown beim Senden in `formatted_body` um.
//!
//! Bewusst nicht `text_markdown` aus ruma: Dort gilt `Vec<String>` als HTML,
//! und `<String>` ginge beim Empfänger verloren. Hier wird rohes HTML immer als
//! Text behandelt.

use matrix_sdk::ruma::OwnedUserId;
use matrix_sdk::ruma::events::Mentions;
use matrix_sdk::ruma::events::room::message::RoomMessageEventContentWithoutRelation;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, TextMergeStream, html};

use crate::mentions::Directory;

/// Die zu sendende Nachricht; ohne Formatierung bleibt sie reiner Text.
/// `@name` wird zu einer Erwähnung, wenn `members` die Person kennt.
pub(crate) fn message_content(
    body: String,
    members: &Directory,
) -> RoomMessageEventContentWithoutRelation {
    let (formatted, mentioned) = convert(&body, members);
    let content = match formatted {
        Some(formatted) => RoomMessageEventContentWithoutRelation::text_html(body, formatted),
        None => RoomMessageEventContentWithoutRelation::text_plain(body),
    };
    if mentioned.is_empty() {
        return content;
    }
    content.add_mentions(Mentions::with_user_ids(mentioned))
}

/// Klartext eines Spoilers: Er darf in Vorschauen und Benachrichtigungen nichts
/// verraten.
pub(crate) const SPOILER_BODY: &str = "[Spoiler]";

pub(crate) fn spoiler(text: &str) -> RoomMessageEventContentWithoutRelation {
    let mut escaped = String::new();
    html::push_html(&mut escaped, std::iter::once(Event::Text(text.into())));
    let formatted = format!(
        "<span data-mx-spoiler>{}</span>",
        escaped.replace('\n', "<br>")
    );
    RoomMessageEventContentWithoutRelation::text_html(SPOILER_BODY, formatted)
}

/// HTML zu `source`, falls das Markdown darin etwas verändert.
pub fn markdown_html(source: &str) -> Option<String> {
    convert(source, &Directory::default()).0
}

fn convert(source: &str, members: &Directory) -> (Option<String>, Vec<OwnedUserId>) {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let events = Parser::new_ext(source, options).map(|event| match event {
        // Ein Zeilenumbruch im Chat soll einer bleiben.
        Event::SoftBreak => Event::HardBreak,
        Event::Html(text) | Event::InlineHtml(text) => Event::Text(text),
        Event::Start(Tag::HtmlBlock) => Event::Start(Tag::Paragraph),
        Event::End(TagEnd::HtmlBlock) => Event::End(TagEnd::Paragraph),
        other => other,
    });
    let (events, mentioned) = link_mentions(TextMergeStream::new(events), members);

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
        return (None, mentioned);
    }

    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    let out = out.trim_end();
    // Ein einzelner Absatz braucht keine Hülle.
    let inline = out
        .strip_prefix("<p>")
        .and_then(|rest| rest.strip_suffix("</p>"))
        .filter(|rest| !rest.contains("<p>"));
    (Some(inline.unwrap_or(out).to_owned()), mentioned)
}

/// Ersetzt `@name` durch Links auf die Person; Code und Links bleiben, wie sie sind.
fn link_mentions<'a>(
    events: impl Iterator<Item = Event<'a>>,
    members: &Directory,
) -> (Vec<Event<'a>>, Vec<OwnedUserId>) {
    let mut out = Vec::new();
    let mut mentioned = Vec::new();
    let mut verbatim = 0_usize;
    for event in events {
        match &event {
            Event::Start(Tag::CodeBlock(_) | Tag::Link { .. } | Tag::Image { .. }) => {
                verbatim += 1;
            }
            Event::End(TagEnd::CodeBlock | TagEnd::Link | TagEnd::Image) => {
                verbatim = verbatim.saturating_sub(1);
            }
            Event::Text(text) if verbatim == 0 => {
                let mut done = 0;
                for (range, user) in members.find(text) {
                    if done < range.start {
                        out.push(Event::Text(text[done..range.start].to_owned().into()));
                    }
                    done = range.end;
                    let mut name = String::new();
                    html::push_html(
                        &mut name,
                        std::iter::once(Event::Text(text[range].to_owned().into())),
                    );
                    let link = format!("<a href=\"{}\">{name}</a>", user.matrix_to_uri());
                    out.push(Event::InlineHtml(link.into()));
                    mentioned.push(user.clone());
                }
                if done > 0 {
                    if done < text.len() {
                        out.push(Event::Text(text[done..].to_owned().into()));
                    }
                    continue;
                }
            }
            _ => {}
        }
        out.push(event);
    }
    (out, mentioned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use matrix_sdk::ruma::events::room::message::MessageType;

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

    #[test]
    fn known_names_become_mentions() {
        let members = Directory::of(&[("Ben", "@ben:demo"), ("Anna Lena", "@anna:demo")]);
        let content = message_content("Hi @ben & @Anna Lena, `@ben`".into(), &members);
        let MessageType::Text(text) = &content.msgtype else {
            panic!("kein Text");
        };
        assert_eq!(text.body, "Hi @ben & @Anna Lena, `@ben`");
        assert_eq!(
            text.formatted.as_ref().unwrap().body,
            "Hi <a href=\"https://matrix.to/#/@ben:demo\">@ben</a> &amp; \
             <a href=\"https://matrix.to/#/@anna:demo\">@Anna Lena</a>, <code>@ben</code>"
        );
        assert_eq!(content.mentions.unwrap().user_ids.len(), 2);
    }

    #[test]
    fn unknown_names_and_code_mention_nobody() {
        let members = Directory::of(&[("Ben", "@ben:demo")]);
        for text in [
            "@carla da?",
            "```\n@ben\n```",
            "[x @ben](https://a.example)",
        ] {
            let content = message_content(text.into(), &members);
            assert!(content.mentions.is_none(), "{text}");
        }
    }
}
