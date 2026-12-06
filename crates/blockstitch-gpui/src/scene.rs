//! The scene types, from blockstitch-view, and the helpers that paint images.

pub use blockstitch_view::scene::*;

/// The SVG text inside a `data:image/svg+xml;utf8,` URL.
pub fn svg_data_url(source: &str) -> Option<String> {
    let body = source.strip_prefix("data:image/svg+xml;utf8,")?;
    let mut out = Vec::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&body[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn attr<'a>(svg: &'a str, name: &str) -> Option<&'a str> {
    let at = svg
        .find(&format!("{name}='"))
        .or_else(|| svg.find(&format!("{name}=\"")))?
        + name.len()
        + 2;
    let end = svg[at..].find(['\'', '"'])?;
    Some(&svg[at..at + end])
}

/// An SVG's width and height attributes.
pub fn svg_size(svg: &str) -> Option<(f64, f64)> {
    Some((
        attr(svg, "width")?.parse().ok()?,
        attr(svg, "height")?.parse().ok()?,
    ))
}

/// The first fill color in an SVG.
pub fn svg_fill(svg: &str) -> Option<String> {
    attr(svg, "fill").map(str::to_owned)
}
