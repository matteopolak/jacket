//! The scope directive shown in front of a top-level signature: `#scope_file`, `#scope_module`
//! or `#scope_export` (what a declaration is under when no directive was written, too).
//!
//! A program's own files show the directive their top level is under as well: the default is
//! `#scope_export`, and a program has no importers, so `#scope_module` and `#scope_export` both
//! reach all of its files.
use std::cell::RefCell;
use std::sync::Arc;

use jaic::ast::File;
use jaic::parser::ide_facts::{self, TopLevelKind, Visibility};
use jaic::source::FileId;

/// The directive for `visibility`.
pub(crate) fn directive(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Export => "#scope_export",
        Visibility::Module => "#scope_module",
        Visibility::File => "#scope_file",
    }
}

/// `signature` with the directive for `visibility` in front; `signature` alone for a
/// declaration that is not top-level.
pub(crate) fn prefixed(visibility: Option<Visibility>, signature: &str) -> String {
    match visibility {
        Some(visibility) => format!("{} {signature}", directive(visibility)),
        None => signature.to_owned(),
    }
}

/// A top-level declaration of a file: its statement's span, the byte its value starts at (or the
/// statement's end), and the directive it is under.
#[derive(Clone, Copy)]
struct Declared {
    from: usize,
    head: usize,
    to: usize,
    visibility: Visibility,
}

impl Declared {
    fn holds(&self, start: usize) -> bool {
        self.from <= start && start <= self.head && start < self.to
    }
}

/// The top-level declarations of `file`.
fn declared(file: &File) -> Vec<Declared> {
    ide_facts::top_level(file)
        .into_iter()
        .filter_map(|item| {
            let TopLevelKind::Decl(decl) = item.kind else {
                return None;
            };
            let to = item.span.end as usize;

            Some(Declared {
                from: item.span.start as usize,
                head: decl
                    .value
                    .get()
                    .map_or(to, |value| value.span.start as usize),
                to,
                visibility: item.visibility,
            })
        })
        .collect()
}

/// How many files `declarations` remembers.
const RECENT_FILES: usize = 16;

/// A file's text with its top-level declarations, most recently asked about first.
type Recent = Vec<(Arc<str>, Arc<[Declared]>)>;

thread_local! {
    /// The files looked up last, by identity of their text: a request asks about one file's
    /// declarations once per name it shows, and the file is parsed for the first of them only.
    /// The text is held, so a reused address cannot be mistaken for a file it no longer holds.
    static RECENT: RefCell<Recent> = const { RefCell::new(Vec::new()) };
}

/// The top-level declarations of the file `text`, parsed once while the file stays among the
/// most recent ones asked about.
fn declarations(text: &Arc<str>) -> Arc<[Declared]> {
    RECENT.with(|recent| {
        let mut recent = recent.borrow_mut();

        if let Some(at) = recent.iter().position(|(held, _)| Arc::ptr_eq(held, text)) {
            let found = recent.remove(at);
            let items = found.1.clone();

            recent.insert(0, found);

            return items;
        }

        #[cfg(test)]
        PARSES.with(|n| n.set(n.get() + 1));

        let syntax = jaic::parser::Syntax::new(FileId(0), text);
        let items: Arc<[Declared]> = declared(&syntax.parse.file).into();

        recent.insert(0, (text.clone(), items.clone()));
        recent.truncate(RECENT_FILES);
        items
    })
}

/// Who can see the top-level declaration of the file `text` that starts at byte `start`: the
/// statement's start, a name it declares, or the header of a procedure it holds. `None` for
/// anything inside a declaration's body (locals, members, nested procedures) and for what is
/// declared nowhere.
pub(crate) fn visibility_at(text: &Arc<str>, start: usize) -> Option<Visibility> {
    declarations(text)
        .iter()
        .find_map(|item| item.holds(start).then_some(item.visibility))
}

#[cfg(test)]
thread_local! {
    static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, needle: &str) -> Option<Visibility> {
        visibility_at(&Arc::from(text), text.find(needle).unwrap())
    }

    #[test]
    fn top_level_declarations_carry_their_scope() {
        let text = "a :: () {}\n#scope_module\nb :: () { c :: () {} }\n#scope_file\nd := 1;\n";

        assert_eq!(at(text, "a ::"), Some(Visibility::Export));
        assert_eq!(at(text, "b ::"), Some(Visibility::Module));
        assert_eq!(at(text, "d :="), Some(Visibility::File));
        assert_eq!(at(text, "() {}\n#scope_module"), Some(Visibility::Export));
    }

    #[test]
    fn a_file_is_parsed_once_for_all_its_lookups() {
        let text: Arc<str> = "a :: () {}\nb :: () {}\n".into();
        let before = PARSES.with(std::cell::Cell::get);

        for _ in 0..50 {
            assert_eq!(visibility_at(&text, 0), Some(Visibility::Export));
            assert_eq!(visibility_at(&text, 11), Some(Visibility::Export));
        }

        assert_eq!(PARSES.with(std::cell::Cell::get) - before, 1);
    }

    #[test]
    fn nested_declarations_have_none() {
        let text = "b :: () { c :: () {} }\nS :: struct { m: int; }\n";

        assert_eq!(at(text, "c ::"), None);
        assert_eq!(at(text, "m:"), None);
    }

    #[test]
    fn prefix_is_added_only_for_known_scopes() {
        assert_eq!(
            prefixed(Some(Visibility::File), "f :: ()"),
            "#scope_file f :: ()"
        );
        assert_eq!(prefixed(None, "f :: ()"), "f :: ()");
    }
}
