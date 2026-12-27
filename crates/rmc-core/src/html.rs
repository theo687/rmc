//! Bereitet `formatted_body` für die Anzeige auf.
//!
//! `matrix-sdk-ui` bereinigt das HTML bereits nach Spezifikation. Hier wird es
//! zusätzlich auf eine Positivliste reduziert: Bilder werden durch ihren
//! Alternativtext ersetzt (fremde Nachrichten laden nichts nach) und Spoiler
//! bleiben verdeckt, bis man sie aufdeckt.

use matrix_sdk::ruma::{
    events::room::message::{FormattedBody, MessageFormat, MessageType},
    html::{Html, NodeData, NodeRef},
};

/// Linkziel, hinter dem ein verdeckter Spoiler steckt.
pub const SPOILER_LINK: &str = "rmc-spoiler:";

/// Das HTML einer Textnachricht, falls sie formatiert ist.
pub(crate) fn formatted_body(msgtype: &MessageType) -> Option<String> {
    let formatted: &FormattedBody = match msgtype {
        MessageType::Text(content) => content.formatted.as_ref(),
        MessageType::Notice(content) => content.formatted.as_ref(),
        MessageType::Emote(content) => content.formatted.as_ref(),
        _ => None,
    }?;
    (formatted.format == MessageFormat::Html).then(|| formatted.body.clone())
}

/// HTML, das gefahrlos dargestellt werden kann. Mit `reveal` werden Spoiler
/// im Klartext gezeigt.
pub fn display_html(html: &str, reveal: bool) -> String {
    let mut out = String::with_capacity(html.len());
    for node in Html::parse(html).children() {
        write_node(&node, reveal, &mut out);
    }
    out
}

fn write_node(node: &NodeRef, reveal: bool, out: &mut String) {
    let element = match node.data() {
        NodeData::Text(text) => return escape(&text.borrow(), out),
        NodeData::Element(element) => element,
        _ => return,
    };
    let attrs = element.attrs.borrow();
    let attr = |name: &str| {
        attrs
            .iter()
            .find(|attr| &*attr.name.local == name)
            .map(|attr| &*attr.value)
    };

    if attr("data-mx-spoiler").is_some() && !reveal {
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
        tag @ ("p" | "div" | "strong" | "b" | "em" | "i" | "u" | "s" | "del" | "code" | "pre"
        | "a" | "ul" | "ol" | "li" | "blockquote" | "h1" | "h2" | "h3" | "h4" | "h5"
        | "h6" | "sup" | "sub" | "table" | "thead" | "tbody" | "tr" | "th" | "td"
        | "caption" | "details" | "summary") => Some(tag),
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
    for child in node.children() {
        write_node(&child, reveal, out);
    }
    if let Some(tag) = tag {
        out.push_str("</");
        out.push_str(tag);
        out.push('>');
    }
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

    #[test]
    fn keeps_formatting() {
        let html = "<p><strong>a</strong> <em>b</em></p><ul><li><code>c</code></li></ul>\
                    <pre><code class=\"language-rust\">x &lt; y\n</code></pre>";
        assert_eq!(display_html(html, false), html);
    }

    #[test]
    fn replaces_images_with_their_text() {
        let html = "hi <img src=\"https://tracker.example/x.png\" alt=\":wave:\">";
        assert_eq!(display_html(html, false), "hi :wave:");
    }

    #[test]
    fn hides_spoilers_until_revealed() {
        let html = "a <span data-mx-spoiler=\"Ende\"><b>geheim</b></span>";
        let hidden = display_html(html, false);
        assert!(!hidden.contains("geheim"));
        assert!(hidden.contains("[Spoiler: Ende"));
        assert_eq!(display_html(html, true), "a <b>geheim</b>");
    }

    #[test]
    fn drops_unsafe_links_scripts_and_reply_fallbacks() {
        let html = "<mx-reply>alt</mx-reply><a href=\"file:///etc/passwd\" onclick=\"x\">l</a>\
                    <script>boom</script><a href=\"https://example.org\">ok</a>";
        assert_eq!(
            display_html(html, false),
            "<a>l</a><a href=\"https://example.org\">ok</a>"
        );
    }
}
