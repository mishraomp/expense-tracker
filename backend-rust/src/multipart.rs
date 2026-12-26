//! `multipart/form-data` parsing with the rules and error texts of busboy.

use memchr::memmem;
use percent_encoding::percent_decode_str;

#[derive(Debug, PartialEq)]
pub struct Part<'a> {
    pub name: Option<String>,
    /// `Some` for a file part. The name is empty when the part has no usable file name.
    pub file: Option<String>,
    pub mime: String,
    pub data: &'a [u8],
}

pub const UNEXPECTED_END: &str = "Multipart: Unexpected end of form";
pub const NO_BOUNDARY: &str = "Multipart: Boundary not found";
const MALFORMED: &str = "Multipart: Malformed part header";

fn latin1(b: &[u8]) -> String {
    b.iter().map(|c| char::from(*c)).collect()
}

fn is_token(c: char) -> bool {
    c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c)
}

fn basename(path: &str) -> String {
    match path.rsplit(['/', '\\']).next().unwrap_or_default() {
        "." | ".." => String::new(),
        base => base.to_owned(),
    }
}

/// The parameters after the first `;` of a header value. `None` when they are malformed.
fn params(s: &str) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    let mut rest = s.trim_start_matches([' ', '\t']);
    while !rest.is_empty() {
        rest = rest.strip_prefix(';')?.trim_start_matches([' ', '\t']);
        let (name, tail) = rest.split_once('=')?;
        if !name.chars().all(is_token) || tail.is_empty() {
            return None;
        }
        let mut value = String::new();
        if let Some(quoted) = tail.strip_prefix('"') {
            let mut chars = quoted.char_indices();
            let end = loop {
                match chars.next()? {
                    (i, '"') => break i + 1,
                    (_, '\\') => match chars.next()?.1 {
                        c @ ('"' | '\\') => value.push(c),
                        c => value.extend(['\\', c]),
                    },
                    (_, c) => value.push(c),
                }
            };
            rest = &quoted[end..];
        } else {
            let end = tail.find([';', ' ', '\t']).unwrap_or(tail.len());
            value.push_str(&tail[..end]);
            rest = &tail[end..];
        }
        let name = name.to_ascii_lowercase();
        if name.ends_with('*') {
            // RFC 5987: charset'language'percent-encoded
            let mut it = value.splitn(3, '\'');
            let (charset, _, text) = (it.next()?, it.next()?, it.next()?);
            let bytes: Vec<u8> = percent_decode_str(text).collect();
            value = if charset.eq_ignore_ascii_case("utf-8") {
                String::from_utf8_lossy(&bytes).into_owned()
            } else {
                latin1(&bytes)
            };
        }
        if !out.iter().any(|(n, _)| *n == name) {
            out.push((name, value));
        }
        rest = rest.trim_start_matches([' ', '\t']);
    }
    Some(out)
}

/// The `boundary` parameter of a content type.
pub fn boundary(content_type: &str) -> Option<String> {
    let (_, tail) = content_type.split_at(content_type.find(';')?);
    params(tail)?.into_iter().find(|(n, _)| n == "boundary").map(|(_, v)| v)
}

/// Browsers escape these three characters in names.
fn unescape(s: &str) -> String {
    s.replace("%0A", "\n").replace("%0a", "\n").replace("%0D", "\r").replace("%0d", "\r").replace("%22", "\"")
}

fn part_header(head: &[u8]) -> Result<Option<Part<'static>>, &'static str> {
    let text = latin1(head).replace("\r\n ", " ").replace("\r\n\t", "\t");
    let (mut disposition, mut content_type) = (None, None);
    for line in text.split("\r\n") {
        let (name, value) = line.split_once(':').ok_or(MALFORMED)?;
        let bad = |c: char| c.is_ascii_control() && c != '\t';
        if name.is_empty() || !name.chars().all(is_token) || value.contains(bad) {
            return Err(MALFORMED);
        }
        let value = value.trim_start_matches([' ', '\t']).to_owned();
        match name.to_ascii_lowercase().as_str() {
            "content-disposition" => disposition = disposition.or(Some(value)),
            "content-type" => content_type = content_type.or(Some(value)),
            _ => {}
        }
    }
    let Some(disposition) = disposition else { return Ok(None) };
    let split = disposition.find(|c| !is_token(c)).unwrap_or(disposition.len());
    let (kind, tail) = disposition.split_at(split);
    let Some(given) = params(tail).filter(|_| kind.eq_ignore_ascii_case("form-data")) else {
        return Ok(None);
    };
    let get = |n: &str| given.iter().find(|(k, v)| k == n && !v.is_empty()).map(|(_, v)| v.as_str());
    let file = get("filename*").or(get("filename")).map(|f| unescape(&basename(f)));
    let mime = content_type
        .and_then(|t| {
            let essence = t.split(';').next()?.trim_end().to_ascii_lowercase();
            let (a, b) = essence.split_once('/')?;
            let valid = !a.is_empty() && !b.is_empty() && a.chars().chain(b.chars()).all(is_token);
            valid.then_some(essence)
        })
        .unwrap_or_else(|| "text/plain".into());
    let file = file.or_else(|| (mime == "application/octet-stream").then(String::new));
    Ok(Some(Part { name: get("name").map(unescape), file, mime, data: &[] }))
}

/// The parts in order, and the error that ends the body, if any. A file that is cut off is included.
pub fn parse<'a>(body: &'a [u8], boundary: &str) -> (Vec<Part<'a>>, Option<&'static str>) {
    let delimiter = format!("\r\n--{boundary}").into_bytes();
    let mut parts = Vec::new();
    // The first boundary may be at the very start, without a line break.
    let mut rest = match body.strip_prefix(&delimiter[2..]) {
        Some(rest) => rest,
        None => match memmem::find(body, &delimiter) {
            Some(at) => &body[at + delimiter.len()..],
            None => return (parts, Some(UNEXPECTED_END)),
        },
    };
    loop {
        if rest.starts_with(b"--") {
            return (parts, None);
        }
        let mut part = None;
        if let Some(head) = rest.strip_prefix(b"\r\n") {
            let end = memmem::find(head, b"\r\n\r\n");
            // Without an end, only the finished lines can be wrong.
            let known = end.or_else(|| memmem::rfind(head, b"\r\n"));
            part = match (known.map(|i| part_header(&head[..i])), end) {
                (Some(Err(e)), _) => return (parts, Some(e)),
                (Some(Ok(p)), Some(_)) => p,
                _ => return (parts, Some(UNEXPECTED_END)),
            };
            // Keep the blank line: for an empty part it also starts the next boundary.
            rest = &head[end.unwrap_or_default() + 2..];
        }
        let skip = if part.is_some() { 2 } else { 0 };
        let Some(at) = memmem::find(rest, &delimiter) else {
            parts.extend(part.filter(|p| p.file.is_some()).map(|p| Part { data: &rest[skip..], ..p }));
            return (parts, Some(UNEXPECTED_END));
        };
        parts.extend(part.map(|p| Part { data: rest.get(skip..at).unwrap_or_default(), ..p }));
        rest = &rest[at + delimiter.len()..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "--B\r\nContent-Disposition: form-data; name=\"file\"; filename=\"C:\\\\dir\\\\a%22b.csv\"\r\n";

    #[test]
    fn reads_files_and_fields() {
        let body = format!(
            "{HEAD}Content-Type: Text/CSV; x=y\r\n\r\n1\r\n2\r\n--B\r\nContent-Disposition: form-data; name=x\r\n\r\n\r\n--B--\r\n"
        );
        let (parts, error) = parse(body.as_bytes(), "B");
        assert_eq!(error, None);
        assert_eq!(parts.len(), 2);
        assert_eq!((parts[0].file.as_deref(), parts[0].mime.as_str()), (Some("a\"b.csv"), "text/csv"));
        assert_eq!(parts[0].data, b"1\r\n2");
        assert_eq!((parts[1].name.as_deref(), parts[1].data), (Some("x"), &b""[..]));
        assert_eq!(parts[1].file, None);
    }

    #[test]
    fn reports_a_body_that_is_cut_off() {
        for body in ["", "junk", "--B", "--B\r\n", "--B\r\nContent-Disp", "--B\r\nX: y\r\n"] {
            assert_eq!(parse(body.as_bytes(), "B"), (vec![], Some(UNEXPECTED_END)), "{body:?}");
        }
        assert_eq!(parse(b"--B\r\n\r\nabc\r\n--B--", "B").1, Some(MALFORMED));
        let body = format!("{HEAD}\r\nabc");
        let (parts, error) = parse(body.as_bytes(), "B");
        assert_eq!((parts.len(), error), (1, Some(UNEXPECTED_END)));
    }

    #[test]
    fn reads_the_boundary() {
        assert_eq!(boundary("multipart/form-data; boundary=\"a b\"").as_deref(), Some("a b"));
        assert_eq!(boundary("multipart/form-data; charset=x; boundary=abc").as_deref(), Some("abc"));
        assert_eq!(boundary("multipart/form-data"), None);
    }

    #[test]
    fn reads_an_encoded_file_name() {
        let p = params("; name=f; filename*=UTF-8''na%C3%AFve.pdf").unwrap();
        assert_eq!(p[1], ("filename*".into(), "naïve.pdf".into()));
    }
}
