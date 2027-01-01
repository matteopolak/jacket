//! `exit_in_module`: a module ends the process.
//!
//! ```jai
//! open_config :: () -> Config {
//!     ...
//!     if !ok exit(1);
//! }
//! ```
//!
//! A library that calls `exit` takes the decision away from the program that uses it: it skips
//! the program's cleanup and cannot be tested. Return an error and let the caller decide.
//!
//! A file is part of a module when it or a directory above it holds a `module.jai` and no
//! `tests` folder lies between them. A call is
//! reported when its checked body always ends the process (the library's `exit`),
//! whatever it is called where it is used. Macros and generated files are left alone. No fix.
use jaic::ast::walk::Node;

use super::{ModuleCalls, effects::Effect, finding};
use crate::Finding;
use crate::walk::{At, Kind, OwnCode, Rule};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "exit_in_module",
    check: super::Check::nodes::<ExitInModule>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct ExitInModule(ModuleCalls);

impl Rule for ExitInModule {
    type Code = OwnCode;

    const ON: &'static [Kind] = &[Kind::Call];
    const TOP_LEVEL: bool = true;

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        if let Some(span) = self.0.find(at.cx, node, Effect::Exit) {
            out.push(finding(
                span,
                "a module should not end the process".into(),
                Some("return an error and let the program decide whether to exit".into()),
            ));
        }
    }
}
