//! SVG-Bilder, etwa Logos als Raumbild, in PNG umwandeln. Die Oberfläche
//! bekommt so nie das fremde SVG selbst zu sehen.

use resvg::{tiny_skia, usvg};

/// Größere Dateien sind für ein Profilbild nicht plausibel.
const MAX_SVG: usize = 1024 * 1024;

pub(crate) fn is_svg(data: &[u8]) -> bool {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    let head = &data[..data.len().min(4096)];
    head.trim_ascii_start().starts_with(b"<") && head.windows(4).any(|tag| tag == b"<svg")
}

/// Quadratisches PNG, das die Fläche ausfüllt; Überstehendes wird beschnitten.
pub(crate) fn to_square_png(data: &[u8], edge: u32) -> Option<Vec<u8>> {
    let tree = parse(data)?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let scale = (edge as f32 / width).max(edge as f32 / height);
    render(&tree, scale, edge, edge)
}

/// PNG im Seitenverhältnis des Bildes, die längere Seite ist `edge` lang.
pub(crate) fn to_png(data: &[u8], edge: u32) -> Option<Vec<u8>> {
    let tree = parse(data)?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let scale = edge as f32 / width.max(height);
    let pixels = |side: f32| ((side * scale).round() as u32).max(1);
    render(&tree, scale, pixels(width), pixels(height))
}

fn parse(data: &[u8]) -> Option<usvg::Tree> {
    if data.len() > MAX_SVG {
        return None;
    }
    let options = usvg::Options {
        // Verweise auf Dateien bleiben leer: Das SVG stammt von anderen und
        // darf nichts vom eigenen Rechner lesen.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            ..Default::default()
        },
        ..Default::default()
    };
    usvg::Tree::from_data(data, &options).ok()
}

/// Zeichnet mittig auf eine Fläche der angegebenen Größe.
fn render(tree: &usvg::Tree, scale: f32, width: u32, height: u32) -> Option<Vec<u8>> {
    let transform = tiny_skia::Transform::from_row(
        scale,
        0.,
        0.,
        scale,
        (width as f32 - tree.size().width() * scale) / 2.,
        (height as f32 - tree.size().height() * scale) / 2.,
    );
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(tree, transform, &mut pixmap.as_mut());
    pixmap.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::{is_svg, to_png, to_square_png};

    #[test]
    fn renders_colors_from_a_style_block() {
        let svg =
            br#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10">
            <style>.a{fill:#ff0000}</style><rect class="a" width="20" height="10"/></svg>"#;
        assert!(is_svg(svg));
        let png = to_square_png(svg, 8).unwrap();
        let pixmap = resvg::tiny_skia::Pixmap::decode_png(&png).unwrap();
        let corner = pixmap.pixel(0, 0).unwrap();
        assert_eq!((corner.red(), corner.alpha()), (255, 255));
    }

    #[test]
    fn keeps_the_aspect_ratio() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"/>"#;
        let png = to_png(svg, 100).unwrap();
        let pixmap = resvg::tiny_skia::Pixmap::decode_png(&png).unwrap();
        assert_eq!((pixmap.width(), pixmap.height()), (100, 50));
    }

    #[test]
    fn other_data_is_no_svg() {
        assert!(!is_svg(b"\x89PNG\r\n\x1a\n<svg"));
        assert!(!is_svg(b"<html></html>"));
    }
}
