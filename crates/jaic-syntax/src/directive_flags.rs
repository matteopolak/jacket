//! The flags each directive takes after a comma: `#run,stallable`, `#insert,scope(x)`.
use crate::diagnostics::{Code, Diagnostic};
use crate::source::Span;

/// A flag a directive takes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Flag {
    pub(crate) name: &'static str,
    /// Parentheses right after the flag hold its operand (`#insert,scope(x)`). After any other
    /// flag they begin the operand of the directive (`#run,stallable(f())`).
    pub(crate) operand: bool,
    /// The directive is whole with this flag, so what follows it is not one: in
    /// `f(#code,null, typed)` `typed` is an argument.
    pub(crate) last: bool,
}

const fn flag(name: &'static str) -> Flag {
    Flag {
        name,
        operand: false,
        last: false,
    }
}

const LIBRARY: &[Flag] = &[
    flag("system"),
    flag("no_dll"),
    flag("no_static_library"),
    flag("link_always"),
];

/// Every directive that takes flags, and the flags it takes. A directive missing here takes none.
const FLAGS: &[(&str, &[Flag])] = &[
    ("assert", &[flag("stallable")]),
    (
        "code",
        &[
            Flag {
                last: true,
                ..flag("null")
            },
            flag("typed"),
            flag("no_block"),
        ],
    ),
    ("foreign_library", LIBRARY),
    ("foreign_system_library", LIBRARY),
    ("import", &[flag("file"), flag("dir"), flag("string")]),
    (
        "insert",
        &[
            Flag {
                operand: true,
                ..flag("scope")
            },
            flag("internal"),
        ],
    ),
    ("library", LIBRARY),
    ("run", &[flag("stallable"), flag("host")]),
    ("string", &[flag("cr")]),
    ("system_library", LIBRARY),
    ("type", &[flag("distinct"), flag("isa")]),
];

/// The flags `#directive` takes.
fn of(directive: &str) -> &'static [Flag] {
    FLAGS
        .iter()
        .find(|(name, _)| *name == directive)
        .map_or(&[], |(_, flags)| flags)
}

/// The flag `name` of `#directive`, when it takes one of that name.
pub(crate) fn find(directive: &str, name: &str) -> Option<Flag> {
    of(directive).iter().copied().find(|flag| flag.name == name)
}

/// The error for a flag `#directive` does not take, written at `span`: it lists the flags it does
/// take, and offers the one `name` misspells.
pub(crate) fn unknown(directive: &str, name: &str, span: Span) -> Diagnostic {
    let known = of(directive);
    let names: Vec<String> = known
        .iter()
        .map(|flag| format!("`{}`", flag.name))
        .collect();
    let takes = match names.as_slice() {
        [] => "it takes none".to_string(),
        [only] => format!("its only flag is {only}"),
        [rest @ .., last] => format!("its flags are {} and {last}", rest.join(", ")),
    };
    let error = Diagnostic::new(
        Code::DirectiveFlag,
        span,
        format!("`#{directive}` has no flag `{name}`; {takes}"),
    );

    match crate::suggest::closest(name, known.iter().map(|flag| flag.name)) {
        Some(near) => error.with_replacement(
            format!("a flag with a similar name exists: `{near}`"),
            span,
            near,
        ),
        None => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_directive_with_flags_is_a_known_one() {
        for (name, _) in FLAGS {
            assert!(crate::lexicon::is_directive(name), "{name}");
        }
    }
}
