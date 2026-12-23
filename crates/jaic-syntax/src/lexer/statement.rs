//! Whole statements of a library file made into one token each: `NAME :: value;` and the checks
//! of a type's layout. The bindings hold thousands of both, and a program uses few.
use super::punct::P;
use super::scan::{Lexer, starts_name};
use super::{ConstantStatement, Tok, skip};
use crate::intern::Local;

/// Which values of constants are read with their file, so their statements are not made into one
/// token: those that hold a directive in `reject`, or one in `suffix` outside brackets.
#[derive(Clone, Copy)]
pub(crate) struct ValueRules {
    pub(crate) reject: &'static [&'static str],
    pub(crate) suffix: &'static [&'static str],
    /// By symbol number, the names a declaration may not take, which the parser refuses.
    pub(crate) refused_names: &'static [bool],
}

impl Lexer<'_> {
    /// Whether a statement of the file's own level can start at the next token: the one before
    /// ended a statement, and every block around it is that of an `#if` the platform picked.
    fn at_file_statement(&self) -> bool {
        // The notes written after a statement belong to it.
        let last = self
            .out
            .iter()
            .rev()
            .map(|t| t.tok)
            .find(|tok| !matches!(tok, Tok::Note(_)));

        self.opaque_braces == 0
            && match last {
                None | Some(Tok::Punct(P::Semi) | Tok::Constant(_) | Tok::LayoutCheck) => true,
                Some(Tok::Punct(P::RBrace)) => self.newline,
                Some(Tok::Directive(name)) => {
                    self.newline
                        && matches!(
                            name.as_str(),
                            "scope_file" | "scope_module" | "scope_export"
                        )
                }
                _ => false,
            }
    }

    /// With the next token at `self.at`: makes the statement there into one token, when it is one
    /// the parse can leave for later whole. False, with nothing made, when it is not.
    pub(super) fn whole_statement(
        &mut self,
        rules: ValueRules,
        local: &mut Option<&mut Local<'_>>,
    ) -> bool {
        if !self.at_file_statement() {
            return false;
        }

        let start = self.at;

        if self.src[start] == b'#' {
            let Some(check) = skip::layout_check(self.text, start) else {
                return false;
            };

            self.at = check.close;
            self.push(Tok::LayoutCheck, start);
            self.at = check.end;

            return true;
        }

        if !starts_name(self.src, start) {
            return false;
        }

        let name_end = super::scan::word_end(self.src, start);
        let Some(from) = skip::colons_end(self.src, name_end) else {
            return false;
        };
        let name = super::scan::intern(local, &self.text[start..name_end]);

        let refused = rules.refused_names.get(name.index() as usize);

        if refused.is_some_and(|&refused| refused) {
            return false;
        }

        let Some(found) = skip::constant_text(self.src, from, rules.reject, rules.suffix) else {
            // `skip_value_after_colons` need not look at it again.
            self.no_skip_at = from;

            return false;
        };
        let constant = self.lits.add_constant(ConstantStatement {
            name,
            name_end: name_end as u32,
            start: found.value.start as u32,
            end: found.value.end as u32,
            newline: found.value.newline,
            procedure: found.procedure,
        });

        self.at = found.value.end;
        self.push(Tok::Constant(constant), start);
        self.at = found.end;

        true
    }
}
