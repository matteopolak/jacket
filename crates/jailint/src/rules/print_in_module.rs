//! `print_in_module`: a module writes to standard output or error.
//!
//! ```jai
//! parse :: (text: string) -> Tree {
//!     print("parsing %\n", text);
//!     ...
//! }
//! ```
//!
//! A library does not know where its output belongs: the program that uses it may be a server,
//! a tool whose output is piped, or a game with no console. Return the text or an error and let
//! the program print it, or log through the logger, which the program can redirect.
//!
//! A file is part of a module when it or a directory above it holds a `module.jai` and no
//! `tests` folder lies between them. A call is
//! reported when its checked body writes to standard output or error (the library's `print`,
//! `write_string`, `write_strings` and `write_builder`), whatever it is called where it is used.
//! Macros and generated files are left alone. No fix.
use jaic::ast::walk::Node;

use super::{ModuleCalls, effects::Effect, finding};
use crate::Finding;
use crate::walk::{At, Kind, OwnCode, Rule};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "print_in_module",
    check: super::Check::nodes::<PrintInModule>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct PrintInModule(ModuleCalls);

impl Rule for PrintInModule {
    type Code = OwnCode;

    const ON: &'static [Kind] = &[Kind::Call];
    const TOP_LEVEL: bool = true;

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        if let Some(span) = self.0.find(at.cx, node, Effect::Output) {
            out.push(finding(
                span,
                "a module should not write to the program's output".into(),
                Some("return the text or an error, or log it, and let the program decide what to print".into()),
            ));
        }
    }
}
