//! Pictures in `data:` URIs: their bytes, and their shape for layout.

/// A URI's media type and bytes.
pub fn decode(uri: &str) -> Option<(&str, Vec<u8>)> {
    read(uri, usize::MAX)
}

/// Decodes no more than about `limit` bytes.
fn read(uri: &str, limit: usize) -> Option<(&str, Vec<u8>)> {
    let (head, data) = uri.strip_prefix("data:")?.split_once(',')?;
    let mime = head.split(';').next()?;
    let bytes = if head.ends_with(";base64") {
        base64(data, limit)?
    } else {
        percent(data, limit)
    };
    Some((mime, bytes))
}

fn base64(text: &str, limit: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity((text.len() / 4 * 3 + 3).min(limit));
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
            if out.len() >= limit {
                break;
            }
        }
    }
    Some(out)
}

fn percent(text: &str, limit: usize) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() && out.len() < limit {
        let hex = (bytes[i] == b'%')
            .then(|| text.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    out
}

/// Width over height, or 1 for a picture that doesn't say.
pub fn aspect(uri: &str) -> f64 {
    // Sizes sit at the start; a JPEG's can follow a thumbnail.
    let limit = match uri.get(..15) {
        Some("data:image/jpeg") => 128 * 1024,
        Some("data:image/png;") => 24,
        _ => 4096,
    };
    read(uri, limit)
        .and_then(|(mime, bytes)| size(mime, &bytes))
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
        .map_or(1.0, |(w, h)| w / h)
}

fn size(mime: &str, b: &[u8]) -> Option<(f64, f64)> {
    let int = |at: usize, n: usize, big: bool| -> Option<f64> {
        let s = b.get(at..at + n)?;
        let add = |acc: u32, v: &u8| (acc << 8) | u32::from(*v);
        Some(f64::from(if big {
            s.iter().fold(0, add)
        } else {
            s.iter().rev().fold(0, add)
        }))
    };
    match mime {
        "image/png" => Some((int(16, 4, true)?, int(20, 4, true)?)),
        "image/gif" => Some((int(6, 2, false)?, int(8, 2, false)?)),
        "image/jpeg" => {
            let mut at = 2;
            loop {
                let marker = (*b.get(at)? == 0xff).then(|| b.get(at + 1)).flatten()?;
                // The frame headers hold the size; C4, C8 and CC aren't one.
                if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                    return Some((int(at + 7, 2, true)?, int(at + 5, 2, true)?));
                }
                at += 2 + int(at + 2, 2, true)? as usize;
            }
        }
        "image/svg+xml" => {
            let text = String::from_utf8_lossy(b);
            let tag = &text[text.find("<svg")?..];
            let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
            let attr = |name: &str| {
                ['"', '\''].iter().find_map(|q| {
                    let (_, rest) = tag.split_once(&format!(" {name}={q}"))?;
                    rest.split(*q).next()
                })
            };
            let px = |name: &str| attr(name)?.trim_end_matches("px").parse::<f64>().ok();
            px("width").zip(px("height")).or_else(|| {
                let v: Vec<f64> = attr("viewBox")?
                    .split([' ', ','])
                    .filter_map(|n| n.parse().ok())
                    .collect();
                Some((*v.get(2)?, *v.get(3)?))
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_shapes_and_bytes() {
        // A PNG header, 64 by 32.
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAEAAAAAg";
        assert_eq!(aspect(png), 2.0);
        assert_eq!(&decode(png).unwrap().1[..4], b"\x89PNG");
        let svg = "data:image/svg+xml,%3Csvg viewBox='0 0 30 10'%3E%3C/svg%3E";
        assert_eq!(aspect(svg), 3.0);
        assert_eq!(decode(svg).unwrap().0, "image/svg+xml");
        assert_eq!(aspect("data:image/gif;base64,R0lGODlhBAACAA=="), 2.0);
        let jpeg = "data:image/jpeg;base64,/9j/4AAEAAD/wAARCAAKABQ=";
        assert_eq!(aspect(jpeg), 2.0);
        for broken in [
            "",
            "x",
            "data:image/png;base64,!",
            "data:image/jpeg;base64,/9g=",
        ] {
            assert_eq!(aspect(broken), 1.0, "{broken}");
        }
    }
}
