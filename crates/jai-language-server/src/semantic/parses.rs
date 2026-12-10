//! Remembering which texts failed to parse.
use jaic::source::FileId;

/// Where the texts parsed lately fail (by hash and length): hover, references, diagnostics
/// and lints each ask about the same open document, and a parse of a large file is a
/// transient tree of tens of MiB each time. Shared by the threads: an open document is parsed
/// on a thread of its own and asked about on the editor's.
static PARSES: std::sync::Mutex<Vec<(u64, usize, Option<usize>)>> =
    std::sync::Mutex::new(Vec::new());

thread_local! {
    /// The text asked about last and its answer: requests on one document ask about the same
    /// text again and again, and comparing bytes is several times faster than hashing them.
    static LAST_PARSE: std::cell::RefCell<(String, Option<usize>)> = const { std::cell::RefCell::new((String::new(), None)) };
}

/// Parse results remembered: one per open document and a few for the texts the repair of a
/// broken document tries. Each is 24 bytes; with fewer than there were open documents, every
/// new compile of a large project parsed all its files again to see that they parse.
pub(super) const PARSES_KEPT: usize = 1024;

pub(crate) fn text_key(text: &str) -> (u64, usize) {
    use std::hash::{Hash, Hasher};
    let mut h = jaic::fxhash::FxHasher::default();

    text.hash(&mut h);
    (h.finish(), text.len())
}

/// Remember that `text` parses (`None`) or fails at a byte offset, for `parse_error`.
pub(crate) fn note_parse(text: &str, error: Option<usize>) {
    let (hash, len) = text_key(text);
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
    if let Some(found) = LAST_PARSE.with(|last| {
        let last = last.borrow();
        (last.0 == text).then_some(last.1)
    }) {
        return found;
    }

    let (hash, len) = text_key(text);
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

        note_parse(text, error);
        error
    };

    LAST_PARSE.with(|last| {
        let mut last = last.borrow_mut();

        last.0.clear();
        last.0.push_str(text);
        last.1 = error;
    });
    error
}
