//! `jaic_numeric_type`: `s128`, `u128`, `float16` or `float128`, number types only jaic has.
//!
//! ```jai
//! total: u128 = 0;
//! ```
//!
//! jaic has 128-bit integers, a 128-bit float and a 16-bit float built in, as extensions to the
//! language's 32- and 64-bit number types. For code that wants to avoid extensions, keep to the
//! 32- and 64-bit types, use Basic's `S128` and `U128` records for wide integers, and store
//! halves with the Float16 module's conversions.
//!
//! Fires on each use of the type names. Off by default (`restriction`). No fix: the replacement
//! depends on the range the code needs.
use jaic::intern::Sym;
use jaic::lexer::Tok;

use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "jaic_numeric_type",
    category: crate::config::Category::Restriction,
    summary: "`s128`, `u128`, `float16` or `float128`, jaic extension number types",
    check,
    scope: super::Scope::File,
    fades: false,
};

/// The built-in number types that only jaic has.
const NAMES: [&str; 4] = ["s128", "u128", "float16", "float128"];

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    let names = NAMES.map(Sym::intern);

    for t in cx.tokens {
        let Tok::Ident(name) = t.tok else {
            continue;
        };

        if !names.contains(&name) {
            continue;
        }

        let help = match name.as_str() {
            "float128" => "use `float64` where its precision is enough",
            "float16" => {
                "compute in `float32`, and store halves with the Float16 module's conversions"
            }
            _ => "use a 64-bit integer, or Basic's `S128` and `U128` records",
        };

        out.push(super::finding(
            t.span,
            format!("`{}` is a jaic extension type", name.as_str()),
            Some(help.into()),
        ));
    }
}
