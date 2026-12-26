//! One clipboard for the computer and a phone in the same network: what the phone sends, and which of the two has the
//! newer thing. The phone cannot tell when something was copied there, only what.
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// More than this is not something to copy.
pub const LARGEST: usize = 40 << 20;
/// More than any head of a request.
pub const HEAD: usize = 16 << 10;

/// The first part of a request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    pub method: String,
    pub path: String,
    pub kind: String,
    pub length: Option<usize>,
    pub chunked: bool,
    /// It waits for a word before it sends the rest.
    pub waits: bool,
}
impl Head {
    /// `None`: not a request. The text ends before the empty line.
    pub fn parse(b: &[u8]) -> Option<Head> {
        let s = std::str::from_utf8(b).ok()?;
        let mut lines = s.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let mut h = Head { method: first.next()?.into(), path: first.next()?.into(), ..Default::default() };
        first.next().filter(|v| v.starts_with("HTTP/1."))?;
        for l in lines.filter(|l| !l.is_empty()) {
            let (k, v) = l.split_once(':')?;
            let v = v.trim();
            match k.to_ascii_lowercase().as_str() {
                "content-type" => h.kind = v.into(),
                "content-length" => h.length = Some(v.parse().ok()?),
                "transfer-encoding" => h.chunked = v.to_ascii_lowercase().contains("chunked"),
                "expect" => h.waits = v.eq_ignore_ascii_case("100-continue"),
                _ => {}
            }
        }
        Some(h)
    }
}
/// Where the first of these bytes begins that look like that.
pub fn find(b: &[u8], what: &[u8]) -> Option<usize> {
    if what.is_empty() {
        return None;
    }
    b.windows(what.len()).position(|w| w == what)
}

/// Not what it says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Garbled;

/// What a body in pieces is made of. `Ok(None)`: more is to come.
pub fn unchunk(mut b: &[u8]) -> Result<Option<Vec<u8>>, Garbled> {
    let mut out = vec![];
    loop {
        let Some(end) = find(&b[..b.len().min(64)], b"\r\n") else { return if b.len() < 64 { Ok(None) } else { Err(Garbled) } };
        let size = std::str::from_utf8(&b[..end]).map_err(|_| Garbled)?.split(';').next().unwrap_or("").trim();
        let n = usize::from_str_radix(size, 16).map_err(|_| Garbled)?;
        if n == 0 {
            return Ok(Some(out));
        }
        if n > LARGEST || out.len() + n > LARGEST {
            return Err(Garbled);
        }
        let rest = &b[end + 2..];
        if rest.len() < n + 2 {
            return Ok(None);
        }
        out.extend_from_slice(&rest[..n]);
        if &rest[n..n + 2] != b"\r\n" {
            return Err(Garbled);
        }
        b = &rest[n + 2..];
    }
}

/// What was on the clipboard of the phone.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Brought {
    /// Nothing at all.
    #[default]
    Nothing,
    Text(String),
    /// A picture as a file has it.
    Picture(Vec<u8>),
    /// Something that only the phone can use, and its type.
    Other(String, Vec<u8>),
}

/// The type of a picture, by its first bytes.
pub fn picture(b: &[u8]) -> Option<&'static str> {
    let at4 = b.get(4..12).unwrap_or(b"");
    Some(match b {
        _ if b.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
        _ if b.starts_with(b"\xff\xd8\xff") => "image/jpeg",
        _ if b.starts_with(b"GIF8") => "image/gif",
        _ if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") => "image/tiff",
        _ if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") => "image/webp",
        _ if [&b"ftypheic"[..], b"ftypheix", b"ftyphevc", b"ftypmif1"].contains(&at4) => "image/heic",
        _ => return None,
    })
}

/// Read what was sent: a form with a `text` and a `file`, or only the thing itself.
pub fn brought(kind: &str, body: &[u8]) -> Brought {
    let text = |b: &[u8]| std::str::from_utf8(b).ok().map(|t| t.trim_matches(['\0', '\u{feff}']).to_string()).filter(|t| !t.trim().is_empty());
    // What programs write for each other, not for people.
    let code = |t: &str| t.starts_with("{\\rtf") || t.starts_with("bplist") || t.trim_start().get(..9).is_some_and(|s| s.eq_ignore_ascii_case("<!doctype"));
    let other = |kind: &str, b: &[u8]| {
        if b.iter().all(|b| b.is_ascii_whitespace() || *b == 0) {
            return Brought::Nothing;
        }
        // It goes back in the head of the answer.
        let plain = !kind.is_empty() && kind.len() < 100 && kind.bytes().all(|b| b == b' ' || b.is_ascii_graphic());
        Brought::Other(if plain { kind } else { "application/octet-stream" }.into(), b.to_vec())
    };
    let Some(parts) = form(kind, body) else {
        return if picture(body).is_some() { Brought::Picture(body.to_vec()) } else { text(body).map_or_else(|| other(kind, body), Brought::Text) };
    };
    if let Some(p) = parts.iter().find(|p| picture(&p.1).is_some()) {
        return Brought::Picture(p.1.to_vec());
    }
    let named = parts.iter().filter(|p| p.0 == "text").find_map(|p| text(&p.1));
    match named.or_else(|| parts.iter().find_map(|p| text(&p.1).filter(|t| !code(t)))) {
        Some(t) => Brought::Text(t),
        None => parts.iter().map(|p| other(&p.2, &p.1)).find(|b| *b != Brought::Nothing).unwrap_or_default(),
    }
}
/// A form without files comes as `text=two+words`, with everything unusual as `%D0`.
fn plain_form(body: &[u8]) -> Option<Vec<Part<'_>>> {
    let decode = |b: &[u8]| {
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            let code = b.get(i + 1..i + 3).filter(|h| b[i] == b'%' && h.iter().all(u8::is_ascii_hexdigit));
            match code.and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()) {
                Some(c) => {
                    out.push(c);
                    i += 3;
                }
                None => {
                    out.push(if b[i] == b'+' { b' ' } else { b[i] });
                    i += 1;
                }
            }
        }
        out
    };
    let parts: Vec<Part> = body
        .split(|b| *b == b'&')
        .filter_map(|p| {
            let (name, value) = p.split_at(p.iter().position(|b| *b == b'=')?);
            Some((String::from_utf8(decode(name)).ok()?, Cow::Owned(decode(&value[1..])), String::new()))
        })
        .collect();
    // Some send anything under this type.
    parts.iter().any(|p| p.0 == "text" || p.0 == "file").then_some(parts)
}
/// The name, content and type of a part of a form.
type Part<'a> = (String, Cow<'a, [u8]>, String);
fn form<'a>(kind: &str, body: &'a [u8]) -> Option<Vec<Part<'a>>> {
    if kind.split(';').next().is_some_and(|k| k.trim().eq_ignore_ascii_case("application/x-www-form-urlencoded")) {
        return plain_form(body);
    }
    if !kind.get(..19)?.eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    let value = |s: &str, k: &str| s.split(';').find_map(|p| p.trim().strip_prefix(k).map(|v| v.trim_matches('"').to_string()));
    let line = format!("--{}", value(kind, "boundary=").filter(|b| !b.is_empty())?);
    let mut out = vec![];
    let mut rest = &body[find(body, line.as_bytes())? + line.len()..];
    let next = format!("\r\n{line}");
    while let Some(part) = rest.strip_prefix(b"\r\n") {
        let Some(end) = find(part, next.as_bytes()) else { break };
        if let Some(h) = find(&part[..end], b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&part[..h]).into_owned();
            let name = head.split("\r\n").filter(|l| l.get(..20).is_some_and(|k| k.eq_ignore_ascii_case("content-disposition:"))).find_map(|l| value(l, "name=")).unwrap_or_default();
            let kind = head.split("\r\n").filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("content-type")).map_or("", |(_, v)| v.trim());
            out.push((name, Cow::Borrowed(&part[h + 4..end]), kind.into()));
        }
        rest = &part[end + next.len()..];
    }
    Some(out)
}

/// Enough of a thing to know it again, and too little to know what it was. A picture may come back from the phone in
/// another format.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Print {
    Text { len: usize, sum: u64 },
    Picture { w: u32, h: u32, cells: Vec<u8> },
}
/// A picture is compared by the brightness of this many squares on each side: small enough for one changed word to show.
pub const CELLS: u32 = 64;
/// How far a square may be off after a picture was packed again.
const OFF: u8 = 6;
/// Pictures larger than this on the longer side are made smaller; those of a phone camera usually are not.
pub const SIDE: u32 = 4096;
impl Print {
    pub fn text(t: &str) -> Print {
        let t = t.replace("\r\n", "\n");
        let t = t.trim();
        // Kept on the disk, so it must not change with the version of the compiler as the standard one may.
        let sum = t.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        Print::Text { len: t.len(), sum }
    }
    /// `small`: the picture made `CELLS` wide and high, four bytes for each point.
    pub fn picture(w: u32, h: u32, small: &[u8]) -> Print {
        let k = (SIDE as f32 / w.max(h).max(1) as f32).min(1.0);
        let side = |n: u32| (n as f32 * k).round() as u32;
        Print::Picture { w: side(w), h: side(h), cells: small.as_chunks::<4>().0.iter().map(|p| ((p[0] as u32 + p[1] as u32 + p[2] as u32) / 3) as u8).collect() }
    }
}
impl PartialEq for Print {
    fn eq(&self, o: &Print) -> bool {
        match (self, o) {
            (Print::Text { len, sum }, Print::Text { len: l, sum: s }) => len == l && sum == s,
            (Print::Picture { w, h, cells }, Print::Picture { w: x, h: y, cells: other }) => {
                w.abs_diff(*x) <= 1 && h.abs_diff(*y) <= 1 && cells.len() == other.len() && cells.iter().zip(other).all(|(a, b)| a.abs_diff(*b) <= OFF)
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    ToComputer,
    ToPhone,
    /// Both have the same already.
    Same,
}
/// Who gets what the other one has. `both`: what the two had after the last time. `fresh`: something was copied on the
/// computer only a moment ago, which decides when there is something new on both sides.
pub fn way(phone: Option<&Print>, computer: Option<&Print>, both: Option<&Print>, fresh: bool) -> Way {
    match (phone, computer) {
        (None, None) => Way::Same,
        (None, Some(_)) => Way::ToPhone,
        (Some(p), None) => {
            if Some(p) == both {
                Way::Same
            } else {
                Way::ToComputer
            }
        }
        (Some(p), Some(c)) if p == c => Way::Same,
        (Some(p), Some(c)) => match (Some(p) != both, Some(c) != both) {
            (true, false) => Way::ToComputer,
            (false, _) => Way::ToPhone,
            (true, true) if fresh => Way::ToPhone,
            (true, true) => Way::ToComputer,
        },
    }
}

/// Do these agree? It takes as long whether they do or not.
pub fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && !a.is_empty() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}
/// Is this somebody in the same house?
pub fn near(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v) => v.is_private() || v.is_link_local() || v.is_loopback(),
        std::net::IpAddr::V6(v) => v.is_loopback() || v.is_unicast_link_local() || v.is_unique_local(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_request() {
        let h = Head::parse(b"POST /secret HTTP/1.1\r\nHost: pc.local\r\nContent-Type: text/plain\r\ncontent-length: 5\r\nExpect: 100-continue").unwrap();
        assert_eq!((h.method.as_str(), h.path.as_str(), h.length, h.chunked, h.waits), ("POST", "/secret", Some(5), false, true));
        for bad in [&b""[..], b"GET", b"GET /", b"GET / FTP/1", b"GET / HTTP/1.1\r\nnonsense", b"GET / HTTP/1.1\r\nContent-Length: -1", b"\xff\xfe"] {
            assert_eq!(Head::parse(bad), None);
        }
    }
    #[test]
    fn puts_the_pieces_together() {
        assert_eq!(unchunk(b"5\r\nhello\r\n1;x=y\r\n!\r\n0\r\n\r\n"), Ok(Some(b"hello!".to_vec())));
        for part in [&b""[..], b"5", b"5\r\nhel", b"5\r\nhello\r\n"] {
            assert_eq!(unchunk(part), Ok(None));
        }
        for bad in [&b"zz\r\n"[..], b"ffffffffffffffff\r\n", b"2\r\nabcd\r\n", &[b'1'; 80]] {
            assert_eq!(unchunk(bad), Err(Garbled));
        }
    }
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\r\n--x\0\xff";
    fn sent(parts: &[(&str, &[u8])]) -> Brought {
        let mut b = vec![];
        for (name, data) in parts {
            b.extend_from_slice(format!("--x1\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"a.b\"\r\nContent-Type: any\r\n\r\n").as_bytes());
            b.extend_from_slice(data);
            b.extend_from_slice(b"\r\n");
        }
        b.extend_from_slice(b"--x1--\r\n");
        brought("multipart/form-data; boundary=x1", &b)
    }
    #[test]
    fn takes_what_was_copied() {
        let text = |t: &str| Brought::Text(t.into());
        assert_eq!(brought("text/plain", "Привет\nвсем".as_bytes()), text("Привет\nвсем"));
        assert_eq!(brought("", PNG), Brought::Picture(PNG.into()));
        assert_eq!(sent(&[("text", b"two words"), ("file", b"{\\rtf1 two words}")]), text("two words"));
        // The name of a picture is not what was copied.
        assert_eq!(sent(&[("text", b"IMG_1.png"), ("file", PNG)]), Brought::Picture(PNG.into()));
        assert_eq!(sent(&[("text", b""), ("file", b"plain")]), text("plain"));
        // Of no use here, but the phone wants it back.
        for b in [&b"<!DOCTYPE html><p>"[..], b"%PDF\xff\xfe"] {
            assert_eq!(sent(&[("text", b" "), ("file", b)]), Brought::Other("any".into(), b.into()));
        }
        assert_eq!(brought("a\nb", b"\xff"), Brought::Other("application/octet-stream".into(), vec![255]));
        assert_eq!(sent(&[("text", b" "), ("file", b"")]), Brought::Nothing);
        assert_eq!(sent(&[]), Brought::Nothing);
        for junk in [&b""[..], b"--x1", b"--x1\r\n", b"--x1\r\n\r\n", b"--x1\r\n\r\n--x1"] {
            assert_eq!(brought("multipart/form-data; boundary=x1", junk), Brought::Nothing);
        }
    }
    #[test]
    fn takes_a_form_without_files() {
        let sent = |b: &str| brought("application/x-www-form-urlencoded; charset=utf-8", b.as_bytes());
        for (form, want) in [
            ("text=%D0%9F%D1%80%D0%B8%D0%B2%D0%B5%D1%82", "Привет"),
            ("text=two+words%0D%0A1%2B1%3D2%26%25&more=x", "two words\r\n1+1=2&%"),
            ("a=b&text=https%3A%2F%2Fexample.com%2F%3Fq%3D1", "https://example.com/?q=1"),
            ("text=100%&x", "100%"),
            ("text=%zz%4", "%zz%4"),
            // Not a form at all.
            ("only words", "only words"),
        ] {
            assert_eq!(sent(form), Brought::Text(want.into()), "{form}");
        }
        assert_eq!((sent("text="), sent("text=+")), (Brought::Nothing, Brought::Nothing));
    }
    #[test]
    fn the_newer_one_goes_over() {
        let [a, b, c] = ["a", "b", "c"].map(Print::text);
        let (a, b, c) = (Some(&a), Some(&b), Some(&c));
        // Copied here, there, on both sides.
        assert_eq!(way(a, b, a, false), Way::ToPhone);
        assert_eq!(way(b, a, a, true), Way::ToComputer);
        assert_eq!((way(b, c, a, true), way(b, c, a, false)), (Way::ToPhone, Way::ToComputer));
        // For the first time.
        assert_eq!((way(a, b, None, true), way(a, b, None, false)), (Way::ToPhone, Way::ToComputer));
        assert_eq!((way(a, a, b, true), way(None, None, a, true), way(a, None, a, false)), (Way::Same, Way::Same, Way::Same));
        assert_eq!((way(None, a, a, false), way(a, None, b, true)), (Way::ToPhone, Way::ToComputer));
    }
    #[test]
    fn knows_a_thing_again() {
        assert_eq!(Print::text("one\r\ntwo\r\n"), Print::text("one\ntwo"));
        let p = |v: u8, w| Print::picture(w, 10, &[v; 256]);
        assert!(p(100, 20) == p(103, 20) && p(100, 20) != p(120, 20) && p(100, 20) != p(100, 23));
        // One word in a screenshot is another one.
        let mut other = [100; 256];
        other[..3].fill(130);
        assert_ne!(p(100, 20), Print::picture(20, 10, &other));
        // Made smaller on the way.
        assert_eq!(p(100, 8064), Print::picture(4096, 5, &[100; 256]));
        assert_ne!(p(1, 1), Print::text(""));
    }
    #[test]
    fn strangers_stay_outside() {
        assert!(same_secret("abc", "abc") && !same_secret("abc", "abd") && !same_secret("abc", "ab") && !same_secret("", ""));
        for (ip, yes) in [("192.168.1.7", true), ("10.0.0.2", true), ("127.0.0.1", true), ("169.254.3.3", true), ("fe80::1", true), ("8.8.8.8", false), ("2a00::1", false)] {
            assert_eq!(near(ip.parse().unwrap()), yes, "{ip}");
        }
    }
}
