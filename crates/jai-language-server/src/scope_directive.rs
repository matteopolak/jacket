//! The scope directive shown in front of a top-level signature: `#scope_file`, `#scope_module`
//! or `#scope_export` (what a declaration is under when no directive was written, too).
//!
//! A program's own files show the directive their top level is under as well: the default is
//! `#scope_export`, and a program has no importers, so `#scope_module` and `#scope_export` both
//! reach all of its files.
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

/// Who can see the top-level declaration of `file` that starts at byte `start`: the statement's
/// start, a name it declares, or the header of a procedure it holds. `None` for anything inside
/// a declaration's body (locals, members, nested procedures) and for what is declared nowhere.
pub(crate) fn visibility_in(file: &File, start: usize) -> Option<Visibility> {
    ide_facts::top_level(file).into_iter().find_map(|item| {
        let TopLevelKind::Decl(decl) = item.kind else {
            return None;
        };
        let (from, to) = (item.span.start as usize, item.span.end as usize);
        let head = decl
            .value
            .get()
            .map_or(to, |value| value.span.start as usize);

        (from <= start && start <= head && start < to).then_some(item.visibility)
    })
}

/// [`visibility_in`] for the file `text`.
pub(crate) fn visibility_at(text: &str, start: usize) -> Option<Visibility> {
    let syntax = jaic::parser::Syntax::new(FileId(0), text);

    visibility_in(&syntax.parse.file, start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, needle: &str) -> Option<Visibility> {
        visibility_at(text, text.find(needle).unwrap())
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
