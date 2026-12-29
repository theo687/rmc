//! Bereitet `formatted_body` für die Anzeige auf.
//!
//! `matrix-sdk-ui` bereinigt das HTML bereits nach Spezifikation. Hier wird es
//! zusätzlich auf eine Positivliste reduziert: Bilder werden durch ihren
//! Alternativtext ersetzt (fremde Nachrichten laden nichts nach), Spoiler
//! bleiben verdeckt, bis man sie aufdeckt, und Erwähnungen werden farbig.

use matrix_sdk::ruma::{
    UserId,
    events::room::message::{FormattedBody, MessageFormat, MessageType},
    html::{ElementData, Html, NodeData, NodeRef},
};

use crate::mentions::{MentionNames, linked_user};

/// Linkziel, hinter dem ein verdeckter Spoiler steckt.
pub const SPOILER_LINK: &str = "rmc-spoiler:";

/// Das HTML einer Textnachricht, falls sie formatiert ist.
pub(crate) fn formatted_body(msgtype: &MessageType) -> Option<String> {
    let formatted: &FormattedBody = match msgtype {
        MessageType::Text(content) => content.formatted.as_ref(),
        MessageType::Notice(content) => content.formatted.as_ref(),
        MessageType::Emote(content) => content.formatted.as_ref(),
        // Bei Anhängen zählt nur ein echter Untertext.
        MessageType::Image(content) => content.formatted_caption(),
        MessageType::File(content) => content.formatted_caption(),
        MessageType::Audio(content) => content.formatted_caption(),
        MessageType::Video(content) => content.formatted_caption(),
        _ => None,
    }?;
    (formatted.format == MessageFormat::Html).then(|| formatted.body.clone())
}

/// Erwähnungen in einer Nachricht und die Flächen dahinter als `#rrggbb`.
pub struct MentionMarks<'a> {
    pub names: &'a MentionNames,
    /// Fläche hinter dem eigenen Namen.
    pub me: &'a str,
    /// Fläche hinter anderen Namen.
    pub other: &'a str,
    /// Namen zusätzlich als Code auszeichnen: nur dafür kann die Textansicht
    /// abgerundete Flächen mit Innenabstand zeichnen.
    pub as_code: bool,
}

/// HTML, das gefahrlos dargestellt werden kann. Mit `reveal` werden Spoiler
/// im Klartext gezeigt.
pub fn display_html(html: &str, reveal: bool, marks: &MentionMarks) -> String {
    let mut writer = Writer {
        reveal,
        marks,
        out: String::with_capacity(html.len()),
    };
    for node in Html::parse(html).children() {
        writer.node(&node, true);
    }
    writer.out
}

struct Writer<'a> {
    reveal: bool,
    marks: &'a MentionMarks<'a>,
    out: String,
}

impl Writer<'_> {
    /// `mark`: ob Namen im Text hervorgehoben werden, also nicht in Code.
    fn node(&mut self, node: &NodeRef, mark: bool) {
        let element = match node.data() {
            NodeData::Text(text) => return self.text(&text.borrow(), mark),
            NodeData::Element(element) => element,
            _ => return,
        };
        if let Some((text, me)) = pill(element, node, self.marks.names) {
            return self.mention(&text, me);
        }
        let attrs = element.attrs.borrow();
        let attr = |name: &str| {
            attrs
                .iter()
                .find(|attr| &*attr.name.local == name)
                .map(|attr| &*attr.value)
        };
        let out = &mut self.out;

        if attr("data-mx-spoiler").is_some() && !self.reveal {
            let reason = attr("data-mx-spoiler").filter(|reason| !reason.is_empty());
            out.push_str("<a href=\"");
            out.push_str(SPOILER_LINK);
            out.push_str("\">[Spoiler");
            if let Some(reason) = reason {
                out.push_str(": ");
                escape(reason, out);
            }
            out.push_str(" – anzeigen]</a>");
            return;
        }

        let tag = match &*element.name.local {
            "mx-reply" | "script" | "style" => return,
            "img" => return escape(attr("alt").or(attr("title")).unwrap_or("[Bild]"), out),
            "br" => return out.push_str("<br>"),
            "hr" => return out.push_str("<hr>"),
            "strike" => Some("del"),
            tag @ ("p" | "div" | "strong" | "b" | "em" | "i" | "u" | "s" | "del" | "code"
            | "pre" | "a" | "ul" | "ol" | "li" | "blockquote" | "h1" | "h2" | "h3"
            | "h4" | "h5" | "h6" | "sup" | "sub" | "table" | "thead" | "tbody" | "tr"
            | "th" | "td" | "caption" | "details" | "summary") => Some(tag),
            // Unbekannte Elemente verschwinden, ihr Inhalt bleibt.
            _ => None,
        };

        if let Some(tag) = tag {
            out.push('<');
            out.push_str(tag);
            let kept = match tag {
                "a" => Some("href"),
                "ol" => Some("start"),
                "code" => Some("class"),
                _ => None,
            };
            if let Some((name, value)) = kept.and_then(|name| Some((name, attr(name)?)))
                && (name != "href" || is_safe_link(value))
            {
                out.push(' ');
                out.push_str(name);
                out.push_str("=\"");
                escape(value, out);
                out.push('"');
            }
            out.push('>');
        }
        let mark = mark && !matches!(tag, Some("a" | "code" | "pre"));
        for child in node.children() {
            self.node(&child, mark);
        }
        if let Some(tag) = tag {
            self.out.push_str("</");
            self.out.push_str(tag);
            self.out.push('>');
        }
    }

    fn text(&mut self, text: &str, mark: bool) {
        let mut done = 0;
        if mark {
            for (range, me) in self.marks.names.find(text) {
                escape(&text[done..range.start], &mut self.out);
                done = range.end;
                self.mention(&text[range], me);
            }
        }
        escape(&text[done..], &mut self.out);
    }

    fn mention(&mut self, text: &str, me: bool) {
        let (open, close) = if self.marks.as_code {
            ("<code>", "</code>")
        } else {
            ("<strong>", "</strong>")
        };
        self.out.push_str(open);
        self.out.push_str("<mark color=\"");
        escape(
            if me { self.marks.me } else { self.marks.other },
            &mut self.out,
        );
        self.out.push_str("\">");
        escape(text, &mut self.out);
        self.out.push_str("</mark>");
        self.out.push_str(close);
    }
}

/// Text einer verlinkten Person und ob es das eigene Konto ist.
fn pill(element: &ElementData, node: &NodeRef, names: &MentionNames) -> Option<(String, bool)> {
    if &*element.name.local != "a" {
        return None;
    }
    let attrs = element.attrs.borrow();
    let href = attrs.iter().find(|attr| &*attr.name.local == "href")?;
    let user = linked_user(&href.value)?;
    let mut text = String::new();
    collect_text(node, &mut text);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = match text.as_str() {
        "" => user.to_string(),
        name if name.starts_with('@') => name.to_owned(),
        name => format!("@{name}"),
    };
    Some((text, names.is_me(&user)))
}

fn collect_text(node: &NodeRef, out: &mut String) {
    if let NodeData::Text(text) = node.data() {
        out.push_str(&text.borrow());
    }
    for child in node.children() {
        collect_text(&child, out);
    }
}

/// Ob das HTML einen Link auf `user` enthält.
pub(crate) fn links_to(html: &str, user: &UserId) -> bool {
    fn any(node: &NodeRef, user: &UserId) -> bool {
        let linked = match node.data() {
            NodeData::Element(element) if &*element.name.local == "a" => element
                .attrs
                .borrow()
                .iter()
                .filter(|attr| &*attr.name.local == "href")
                .any(|attr| linked_user(&attr.value).is_some_and(|linked| linked == user)),
            _ => false,
        };
        linked || node.children().any(|child| any(&child, user))
    }
    Html::parse(html).children().any(|node| any(&node, user))
}

/// Reiner Text als HTML, das genauso aussieht.
pub fn plain_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    escape(text, &mut out);
    // HTML fasst Leerraum sonst zusammen.
    out.replace("  ", "\u{a0} ")
        .replace("\n ", "\n\u{a0}")
        .replace('\n', "<br>")
}

/// Ob das HTML Code im laufenden Text enthält, also außerhalb von Codeblöcken.
pub fn has_inline_code(html: &str) -> bool {
    fn any(node: &NodeRef) -> bool {
        if let NodeData::Element(element) = node.data() {
            match &*element.name.local {
                "pre" => return false,
                "code" => return true,
                _ => {}
            }
        }
        node.children().any(|child| any(&child))
    }
    Html::parse(html).children().any(|node| any(&node))
}

/// Ziele, die ein Klick an das Betriebssystem weitergeben darf.
pub fn is_safe_link(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| {
        ["https", "http", "mailto", "matrix"]
            .iter()
            .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
    })
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> MentionNames {
        MentionNames {
            own_id: Some("@du:demo".into()),
            names: vec![("du".into(), true), ("room".into(), true)],
        }
    }

    fn show(html: &str, reveal: bool) -> String {
        let marks = MentionMarks {
            names: &names(),
            me: "#00ff00",
            other: "#eeeeee",
            as_code: false,
        };
        display_html(html, reveal, &marks)
    }

    #[test]
    fn keeps_formatting() {
        let html = "<p><strong>a</strong> <em>b</em></p><ul><li><code>c</code></li></ul>\
                    <pre><code class=\"language-rust\">x &lt; y\n</code></pre>";
        assert_eq!(show(html, false), html);
    }

    #[test]
    fn replaces_images_with_their_text() {
        let html = "hi <img src=\"https://tracker.example/x.png\" alt=\":wave:\">";
        assert_eq!(show(html, false), "hi :wave:");
    }

    #[test]
    fn hides_spoilers_until_revealed() {
        let html = "a <span data-mx-spoiler=\"Ende\"><b>geheim</b></span>";
        let hidden = show(html, false);
        assert!(!hidden.contains("geheim"));
        assert!(hidden.contains("[Spoiler: Ende"));
        assert_eq!(show(html, true), "a <b>geheim</b>");
    }

    #[test]
    fn drops_unsafe_links_scripts_and_reply_fallbacks() {
        let html = "<mx-reply>alt</mx-reply><a href=\"file:///etc/passwd\" onclick=\"x\">l</a>\
                    <script>boom</script><a href=\"https://example.org\">ok</a>";
        assert_eq!(
            show(html, false),
            "<a>l</a><a href=\"https://example.org\">ok</a>"
        );
    }

    #[test]
    fn marks_mentions_but_not_inside_code() {
        let html = "<b>x</b> <a href=\"https://matrix.to/#/@du:demo\">Du</a>, \
                    <a href=\"https://matrix.to/#/@ben:demo\">@Ben</a> @room <code>@du</code>";
        assert_eq!(
            show(html, false),
            "<b>x</b> <strong><mark color=\"#00ff00\">@Du</mark></strong>, \
             <strong><mark color=\"#eeeeee\">@Ben</mark></strong> \
             <strong><mark color=\"#00ff00\">@room</mark></strong> <code>@du</code>"
        );
    }

    #[test]
    fn foreign_marks_are_dropped() {
        assert_eq!(show("<mark color=\"#ff0000\">x</mark>", false), "x");
    }

    #[test]
    fn plain_text_keeps_its_look() {
        assert_eq!(
            plain_html("a <b>  c\n d & e"),
            "a &lt;b&gt;\u{a0} c<br>\u{a0}d &amp; e"
        );
        assert_eq!(
            show(&plain_html("@du\n<i>"), false),
            "<strong><mark color=\"#00ff00\">@du</mark></strong><br>&lt;i&gt;"
        );
    }

    #[test]
    fn code_blocks_are_not_inline_code() {
        assert!(!has_inline_code("<p>a</p><pre><code>b</code></pre>"));
        assert!(has_inline_code("<ul><li>a <code>b</code></li></ul>"));
    }

    #[test]
    fn finds_links_to_a_person_at_any_depth() {
        let html = "<p><b><a href=\"https://matrix.to/#/@du:demo\">x</a></b></p>";
        let user = |id| <&UserId>::try_from(id).unwrap();
        assert!(links_to(html, user("@du:demo")));
        assert!(!links_to(html, user("@ben:demo")));
    }
}
