//! Remembering which texts failed to parse.
use jaic::source::FileId;

/// Where the texts parsed lately fail (by hash and length): hover, references, diagnostics
/// and lints each ask about the same open document, and a parse of a large file is a
/// transient tree of tens of MiB each time. Shared by the threads: an open document is parsed
/// on a thread of its own and asked about on the editor's.
static PARSES: std::sync::Mutex<Vec<(u64, usize, Option<usize>)>> =
    std::sync::Mutex::new(Vec::new());

thread_local! {
    /// The text asked about last (by its key) and its answer: requests on one document ask about
    /// the same text again and again.
    static LAST_PARSE: std::cell::Cell<((u64, usize), Option<usize>)> = const { std::cell::Cell::new(((0, 0), None)) };
}

/// Parse results remembered: one per open document and a few for the texts the repair of a
/// broken document tries. Each is 24 bytes; with fewer than there were open documents, every
/// new compile of a large project parsed all its files again to see that they parse.
pub(super) const PARSES_KEPT: usize = 1024;

/// What a text is told from another by: its hash (`semantic::text_hash`, the one content hash
/// of this crate) and its length.
pub(crate) fn text_key(text: &str) -> (u64, usize) {
    (crate::semantic::text_hash(text.as_bytes()), text.len())
}

/// Remember that the text with this `key` parses (`None`) or fails at a byte offset, for
/// `parse_error`.
pub(crate) fn note_parse(key: (u64, usize), error: Option<usize>) {
    let (hash, len) = key;
    let mut p = PARSES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    p.retain(|e| (e.0, e.1) != (hash, len));

    if p.len() >= PARSES_KEPT {
        p.remove(0);
    }

    p.push((hash, len, error));
}

/// Whether every one of `files` lexes and parses. A compile of a program from such text checks,
/// and answers everything an older one can (completion after an unchanged prefix), so it takes
/// the older compiles' place.
pub(super) fn parses(
    files: &std::collections::BTreeMap<std::path::PathBuf, std::sync::Arc<[u8]>>,
) -> bool {
    files
        .values()
        .all(|bytes| std::str::from_utf8(bytes).is_ok_and(|text| parse_error(text).is_none()))
}

/// Where `text` fails to lex or parse (a byte offset), if it does.
pub(crate) fn parse_error(text: &str) -> Option<usize> {
    parse_error_keyed(text, text_key(text))
}

/// [`parse_error`] of a text whose `key` is known (an open document's), so it is not hashed again.
pub(crate) fn parse_error_keyed(text: &str, key: (u64, usize)) -> Option<usize> {
    let (last, found) = LAST_PARSE.get();

    if last == key {
        return found;
    }

    let (hash, len) = key;
    let known = PARSES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|e| (e.0, e.1) == (hash, len))
        .map(|e| e.2);
    let error = if let Some(found) = known {
        found
    } else {
        let error = jaic::parser::parse_file(FileId(0), text)
            .err()
            .map(|d| d.span.start as usize);

        note_parse(key, error);
        error
    };

    LAST_PARSE.set((key, error));
    error
}
