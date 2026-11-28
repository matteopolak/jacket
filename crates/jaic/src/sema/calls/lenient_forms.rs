//! Rejections of forms the checker can read past, found while
//! checking rather than while parsing (the parser's are in `lenient.rs`).
//!
//! Each builds its warning through `leniency_warning`, so it is silent outside the program's own
//! files; the callers sit where jaic takes the lenient path.

use super::{Compiler, Diagnostic, Span, Sym, TypeId};
use crate::diagnostics::Code;

impl Compiler {
    /// `#caller_location` somewhere other than the default value of a parameter.
    pub(in crate::sema) fn reject_caller_location_outside_default(&mut self, span: Span) {
        let d = Diagnostic::new(
            Code::CallerLocationOutsideDefault,
            span,
            "`#caller_location` is only allowed as the default value of a parameter",
        );

        self.reject(
            d.with_label("this is the location of the line itself")
                .with_help(
                    "write `#location()` for the place of this line, or take `loc := #caller_location` as a parameter and pass `loc` on",
                ),
        );
    }

    /// `..xs` next to other arguments for the same variadic parameter.
    pub(in crate::sema) fn reject_spread_with_other_arguments(&mut self, span: Span) {
        let d = Diagnostic::new(
            Code::SpreadWithOtherArguments,
            span,
            "`..` spreads into a variadic parameter by itself",
        );

        self.reject(
            d.with_label("other arguments also fill this parameter")
                .with_help(
                    "pass the spread alone, or collect all the values into one array first and spread that",
                ),
        );
    }

    /// A procedure cast straight to an integer type.
    pub(in crate::sema) fn reject_procedure_cast_to_integer(&mut self, span: Span, target: TypeId) {
        let name = self.ty.types.name(target);
        let d = Diagnostic::new(
            Code::ProcedureCastToInteger,
            span,
            format!("a procedure cannot be cast to `{name}` directly"),
        );

        self.reject(
            d.with_label("this casts a procedure to a number")
                .with_help(format!(
                    "cast it to a pointer first: `cast({name}) cast(*void) procedure`"
                )),
        );
    }

    /// A positional struct literal that gives fewer values than the struct has members, the
    /// rest taking their defaults.
    pub(in crate::sema) fn reject_positional_literal_leaves_defaults(
        &mut self,
        members: &[(Option<Sym>, TypeId, u64)],
        given: usize,
        span: Span,
    ) {
        let d = Diagnostic::new(
            Code::PositionalLiteralDefaults,
            span,
            "not enough values in this struct literal",
        );
        let left: Vec<String> = members
            .iter()
            .skip(given)
            .filter_map(|m| m.0)
            .map(|n| format!("`{n}`"))
            .collect();

        self.reject(
            d.with_label(format!("{} left to the default", left.join(", ")))
                .with_help(
                    "give a value for every member, or name the members you set (`.{ a = 1 }`)",
                ),
        );
    }

    /// `*x` of a macro parameter that the call binds to a number or bool constant.
    pub(in crate::sema) fn reject_address_of_macro_constant(&mut self, span: Span, name: &str) {
        let d = Diagnostic::new(
            Code::AddressOfMacroConstant,
            span,
            format!("`{name}` is a constant here, and a constant has no address"),
        );

        self.reject(
            d.with_label("a call gives this macro parameter a constant")
                .with_help(format!(
                    "copy it into a variable first: `copy := {name};`, then take `*copy`"
                )),
        );
    }

    /// An untyped `.{..}` literal where a dynamic array is expected.
    pub(in crate::sema) fn reject_struct_literal_as_dynamic_array(
        &mut self,
        span: Span,
        ty: TypeId,
    ) {
        let name = self.ty.types.name(ty);
        let d = Diagnostic::new(
            Code::ArrayFromStructLiteral,
            span,
            "an untyped `.{..}` literal is not a dynamic array",
        );

        self.reject(
            d.with_label(format!("a literal of {name} is wanted here"))
                .with_help(format!("name the type: `{name}.{{ .. }}`")),
        );
    }
}
