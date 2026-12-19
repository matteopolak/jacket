//! Names for text a compile produced, such as the string an `#insert` expands to.
//!
//! The debugger and the language server name the same text with the same document address, so
//! a breakpoint set in the document the editor shows applies when that text is built, and a
//! later build that produces the same text finds it again:
//!
//! ```text
//! jai-expansion:///app/keywords.jai?12:4:9f2c61d07a3b8e45
//!                  |                 |  | |
//!                  file of the       |  | hash of the text
//!                  `#insert`         |  column of the `#insert`
//!                                    line of the `#insert` (from 0)
//! ```
//!
//! A hash that no longer matches (the text changed) names different text, so a breakpoint set
//! on the old one stays unverified.
use crate::source::Span;

/// The scheme of a generated text's address.
pub const SCHEME: &str = "jai-expansion:";

/// The scheme and the empty host of a generated text's address.
pub const PREFIX: &str = "jai-expansion://";

/// Where a generated text was inserted, and a hash of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site<'a> {
    /// The file the `#insert` is in.
    pub file: &'a str,
    /// Line of the `#insert`, from 0.
    pub line: u32,
    /// Column of the `#insert` in UTF-16 units, from 0.
    pub character: u32,
    /// Hash of the generated text, when the address has one.
    pub hash: Option<&'a str>,
}

/// A hash of `text` for an address: 16 hexadecimal digits that agree across machines and runs.
///
/// ```
/// assert_eq!(jaic::generated::hash("x := 1;\n").len(), 16);
/// assert_eq!(
///     jaic::generated::hash("x := 1;\n"),
///     jaic::generated::hash("x := 1;\n")
/// );
/// assert_ne!(
///     jaic::generated::hash("x := 1;\n"),
///     jaic::generated::hash("x := 2;\n")
/// );
/// ```
pub fn hash(text: &str) -> String {
    // FNV-1a, 64 bits.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;

    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }

    format!("{hash:016x}")
}

/// The address of the text generated at `line`:`character` of `file`.
///
/// ```
/// let uri = jaic::generated::uri("/app/keywords.jai", 12, 4, "x := 1;\n");
///
/// assert!(uri.starts_with("jai-expansion:///app/keywords.jai?12:4:"));
/// ```
pub fn uri(file: &str, line: u32, character: u32, text: &str) -> String {
    format!("{PREFIX}{file}?{line}:{character}:{}", hash(text))
}

/// The site an address names, or `None` when it is not an address of generated text.
///
/// ```
/// let uri = jaic::generated::uri("/app/keywords.jai", 12, 4, "x := 1;\n");
/// let site = jaic::generated::parse(&uri).unwrap();
///
/// assert_eq!(
///     (site.file, site.line, site.character),
///     ("/app/keywords.jai", 12, 4)
/// );
/// assert_eq!(
///     site.hash,
///     Some(jaic::generated::hash("x := 1;\n")).as_deref()
/// );
/// ```
pub fn parse(uri: &str) -> Option<Site<'_>> {
    let rest = uri.strip_prefix(PREFIX)?;
    let (file, at) = rest.rsplit_once('?')?;
    let mut parts = at.splitn(3, ':');
    let line = parts.next()?.parse().ok()?;
    let character = parts.next()?.parse().ok()?;
    let hash = parts.next().filter(|h| !h.is_empty());

    Some(Site {
        file,
        line,
        character,
        hash,
    })
}

/// An address as an editor may hand it back: VS Code drops the empty host (`jai-expansion:/app/x.jai`)
/// and percent-encodes the query of a document that has no file (`6%3A0%3A9f2c`). Anything else
/// comes back unchanged.
///
/// ```
/// let encoded = "jai-expansion:/app/my%20file.jai?6%3A0%3Aabc";
///
/// assert_eq!(
///     jaic::generated::decode(encoded),
///     "jai-expansion:///app/my file.jai?6:0:abc"
/// );
/// assert_eq!(jaic::generated::decode("/app/x.jai"), "/app/x.jai");
/// // A drive is part of the path, not a leading `/` of the URI.
/// assert_eq!(
///     jaic::generated::decode("jai-expansion:/C%3A/app/x.jai?6%3A0%3Aabc"),
///     "jai-expansion://C:/app/x.jai?6:0:abc"
/// );
/// ```
pub fn decode(uri: &str) -> String {
    let Some(rest) = uri.strip_prefix(SCHEME) else {
        return uri.to_string();
    };
    let rest = rest.strip_prefix("//").unwrap_or(rest);

    // A path starts at `/`, or on Windows at a drive (`C:\...`, or `/C:/...` as a URI has it).
    if !rest.starts_with('/') && !starts_with_drive(rest) {
        return uri.to_string();
    }

    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| rest.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());

        if let Some(byte) = escaped {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }

    match String::from_utf8(out) {
        Ok(decoded) => {
            let path = decoded
                .strip_prefix('/')
                .filter(|path| starts_with_drive(path))
                .unwrap_or(&decoded);

            format!("{PREFIX}{path}")
        }
        Err(_) => uri.to_string(),
    }
}

/// Whether `path` starts with a Windows drive, `C:`.
fn starts_with_drive(path: &str) -> bool {
    matches!(path.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic())
}

/// The address with the file replaced: the same site and text in the canonical path of the
/// file, which is how the compiler names files.
pub fn with_file(uri: &str, file: &str) -> Option<String> {
    let site = parse(uri)?;
    let at = format!("{}:{}", site.line, site.character);

    Some(match site.hash {
        Some(hash) => format!("{PREFIX}{file}?{at}:{hash}"),
        None => format!("{PREFIX}{file}?{at}"),
    })
}

/// A short name for an editor tab: `#insert at keywords.jai:13:5` (lines and columns from 1).
///
/// ```
/// let uri = jaic::generated::uri("/app/keywords.jai", 12, 4, "x := 1;\n");
///
/// assert_eq!(jaic::generated::title(&uri), "#insert at keywords.jai:13:5");
/// ```
pub fn title(uri: &str) -> String {
    match parse(uri) {
        Some(site) => {
            let name = std::path::Path::new(site.file)
                .file_name()
                .map_or(site.file.into(), |n| n.to_string_lossy());

            format!("#insert at {name}:{}:{}", site.line + 1, site.character + 1)
        }
        None => uri.to_string(),
    }
}

/// The line and column (UTF-16 units, from 0) of byte offset `byte` in `text`.
pub fn position(text: &str, byte: usize) -> (u32, u32) {
    let byte = text.floor_char_boundary(byte.min(text.len()));
    let before = &text[..byte];
    let line = before.matches('\n').count() as u32;
    let start = before.rfind('\n').map_or(0, |n| n + 1);

    (line, before[start..].encode_utf16().count() as u32)
}

/// The span widened back to the directive written before it (`#insert` in `#insert -> string {`),
/// so the site is where the directive starts. `None` when the text before the span is not one.
pub fn widen_to_directive(text: &str, span: Span, names: &[&str]) -> Option<Span> {
    let start = span.start as usize;

    if start > text.len() {
        return None;
    }

    let from = text.floor_char_boundary(start.saturating_sub(512));
    let before = &text[from..start];
    let mut at = before.len();

    while let Some(hash) = before[..at].rfind('#') {
        let between = &before[hash..];

        if between.contains([';', '{', '}']) {
            return None;
        }

        let word: String = between[1..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();

        if names.contains(&word.as_str()) {
            return Some(Span {
                start: (from + hash) as u32,
                ..span
            });
        }

        at = hash;
    }

    None
}

/// The address of the text an `#insert` at `span` of `text` (the file `file`) generated.
pub fn insert_uri(file: &str, text: &str, span: Span, generated: &str) -> String {
    let site = widen_to_directive(text, span, &["insert"]).unwrap_or(span);
    let (line, character) = position(text, site.start as usize);

    uri(file, line, character, generated)
}
