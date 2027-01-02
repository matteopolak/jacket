//! `magic_number`: an unexplained number in arithmetic, a comparison or an assignment.
//!
//! ```jai
//! if elapsed > 8640 retry();         // what is 8640?
//! angle := turn * 1.0472;
//! ```
//!
//! A named constant (`RETRY_AFTER :: 8640;`) says what the number means and keeps every use in
//! step when it changes.
//!
//! Only a literal written directly as an operand of `+ - * / %`, of a comparison, or as the
//! value of an assignment (`x = 37;`, `x += 37;`) is reported. Arguments, indexes, array and
//! struct literals, `return` values, `case` labels and declarations (`x := 37;` already names
//! the number) are left alone, and so is anything inside a constant declaration, a type, a
//! `#run` or an `#asm` block. Bitwise and shift operators are idioms with their own numbers and
//! are skipped too.
//!
//! These numbers are never reported:
//! - integers whose magnitude is below `magic-number-min` (default 3: `-2` to `2`);
//! - powers of two (`4`, `64`, `4096`), all-ones masks (`255`, `1023`) and integers written in
//!   hex, octal or binary;
//! - floats with an allowed whole value (`2.0`) or a short binary fraction (`0.5`, `0.25`,
//!   `1.5`);
//! - `10`, `100`, `1000` and anything listed in `magic-number-allow`.
//!
//! A printable character, tab, newline or carriage return code compared with a byte of a
//! `string` (`text[i] >= 97`, `c == 92` with `c := text[i]`, or `it` in `for text`) is fixed to
//! `#char "a"` or `#char "\\"`. In `<`, `<=`, `>` and `>=` only digits, `a z A Z f F`, space and
//! `~` are rewritten: the usual ends of a character range.
//!
//! The body of a `@test` or `@bench` procedure is skipped unless `magic-number-in-tests` is set:
//! test data is full of expected values. Generated files are skipped. Off by default.
use jaic::ast::walk::{Node, walk};
use jaic::ast::{AssignOp, BinOp, ExprKind as E, StmtKind as S, UnOp};
use jaic::ast::{DeclKind, Expr, ForOver, Spelling, Stmt};
use jaic::sema::EntityId;
use jaic::types::TypeKind;

use super::{finding, replacing};
use crate::Finding;
use crate::syntax::{Cx, ProcSite};
use crate::walk::{At, Kind, Rule, Written};

/// Numbers allowed whatever the configuration says.
const ALWAYS: &[f64] = &[10.0, 100.0, 1000.0];

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "magic_number",
    check: super::Check::nodes::<MagicNumber>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct MagicNumber {
    /// [`test_spans`] of the file, worked out at the first procedure.
    tests: Option<Vec<jaic::source::Span>>,
    /// The procedure at hand is a test that is left alone.
    skip: bool,
    /// [`text_bytes`] of the procedure at hand.
    text_bytes: Vec<EntityId>,
}

impl Rule for MagicNumber {
    type Code = Written;

    const ON: &'static [Kind] = &[Kind::Procedure, Kind::Expr];

    fn procedure<'a>(&mut self, cx: &Cx<'a>, p: &ProcSite<'a>, _out: &mut Vec<Finding>) {
        let tests = self.tests.get_or_insert_with(|| test_spans(cx));

        self.skip = !cx.magic_numbers.in_tests
            && tests
                .iter()
                .any(|t| t.start <= p.header.span.start && p.header.span.end <= t.end);
        self.text_bytes = if self.skip {
            Vec::new()
        } else {
            text_bytes(cx, &p.body.stmts)
        };
    }

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;

        if self.skip {
            return;
        }

        let Some(e) = node.expr() else {
            return;
        };
        let Some(value) = number(e) else {
            return;
        };
        let Some(place) = at.up.last().and_then(|parent| place(*parent, e)) else {
            return;
        };

        if allowed(cx, value) {
            return;
        }

        // The literals under a number have a sign for a parent, which is no place, so only what
        // holds the number can rule it out.
        let under_skipped =
            (0..at.up.len()).any(|i| skipped(at.up[i], i.checked_sub(1).map(|above| at.up[above])));

        if under_skipped || skipped(node, at.up.last().copied()) {
            return;
        }

        // Compared with a byte: almost always a character code, and `#char` says which.
        if let Some(c) = byte_character(cx, at.up, &self.text_bytes, e, value) {
            out.push(replacing(
                e.span,
                format!("magic number `{}` in {place}", cx.src(e.span)),
                format!("write the character: `{c}`"),
                (e.span.start as usize, e.span.end as usize),
                c,
                true,
            ));
            return;
        }

        let help = match char_literal(value) {
            Some(c) if equality(at.up.last().copied()) => {
                format!("if this is a character, write `{c}`")
            }
            _ => "name it with a constant (`NAME :: value;`), or add it to `[lint] magic_number_allow`".into(),
        };

        out.push(finding(
            e.span,
            format!("magic number `{}` in {place}", cx.src(e.span)),
            Some(help),
        ));
    }
}

/// Nodes whose numbers are not magic: constant declarations, types, `#run` and `#asm`.
fn skipped(n: Node, parent: Option<Node>) -> bool {
    match n {
        Node::Stmt(s) => matches!(&s.kind, S::Decl(d) if d.kind == DeclKind::Const),
        Node::Expr(e) => {
            if matches!(
                e.kind,
                E::Run { .. } | E::Asm(_) | E::ArrayType { .. } | E::TypeDirective { .. }
            ) {
                return true;
            }

            // The type of a declaration or a cast.
            let is = |t: Option<&Expr>| t.is_some_and(|t| std::ptr::eq(t, e));

            match parent {
                Some(Node::Stmt(s)) => matches!(&s.kind, S::Decl(d) if is(d.ty.as_ref())),
                Some(Node::Expr(p)) => {
                    matches!(&p.kind, E::Cast { ty, .. } if is(ty.as_deref()))
                }
                None => false,
            }
        }
    }
}

/// Where a number written as `e` under `parent` counts as magic, said for the message.
fn place(parent: Node, e: &Expr) -> Option<&'static str> {
    match parent {
        Node::Expr(p) => match &p.kind {
            E::Binary(op, ..) => match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                    Some("arithmetic")
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    Some("a comparison")
                }
                _ => None,
            },
            _ => None,
        },
        Node::Stmt(s) => match &s.kind {
            S::Assign {
                op,
                rhs,
                ..
            } => {
                let arithmetic = match op {
                    AssignOp::Assign => true,
                    AssignOp::Op(op) => matches!(
                        op,
                        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
                    ),
                };
                (arithmetic && rhs.iter().any(|r| std::ptr::eq(r, e))).then_some("an assignment")
            }
            _ => None,
        },
    }
}

/// The parent is `==` or `!=`, where a character code is likely.
fn equality(parent: Option<Node>) -> bool {
    matches!(
        parent.and_then(Node::expr).map(|p| &p.kind),
        Some(E::Binary(BinOp::Eq | BinOp::Ne, ..))
    )
}

/// The value of a decimal number literal, with any sign in front of it.
fn number(e: &Expr) -> Option<f64> {
    match &e.kind {
        E::Unary(UnOp::Neg, inner) => number(inner).map(|v| -v),
        E::Unary(UnOp::Plus, inner) => number(inner),
        // `0xFF`, `0b1010`: written as a bit pattern on purpose.
        E::Int(v, spelling) => (*spelling != Spelling::Radix).then_some(v.get() as f64),
        E::Float(v, _) => Some(v.value()),
        _ => None,
    }
}

/// The number needs no name.
fn allowed(cx: &Cx, value: f64) -> bool {
    let settings = &cx.magic_numbers;

    if ALWAYS
        .iter()
        .chain(&settings.allow)
        .any(|a| a.abs().to_bits() == value.abs().to_bits())
    {
        return true;
    }

    let magnitude = value.abs();

    if magnitude.fract() == 0.0 {
        return magnitude < settings.min
            || power_of_two(magnitude)
            || power_of_two(magnitude + 1.0);
    }

    // `0.5`, `0.25`, `1.5`, `0.125`: halves, quarters and eighths.
    (magnitude * 8.0).fract() == 0.0
}

fn power_of_two(v: f64) -> bool {
    // 2^64 from a shift: exact, where `powi`'s precision is unspecified.
    v >= 1.0 && v < (1u128 << 64) as f64 && (v as u64).is_power_of_two()
}

/// `e` is compared with a byte read from a `string` and `value` is a character `#char` can
/// spell: how to write it (`#char "a"`, `#char "\\"`, `#char "\t"`).
fn byte_character(
    cx: &Cx,
    ancestors: &[Node],
    text_bytes: &[EntityId],
    e: &Expr,
    value: f64,
) -> Option<String> {
    let Some(Node::Expr(p)) = ancestors.last() else {
        return None;
    };
    let E::Binary(op, a, b) = &p.kind else {
        return None;
    };
    let other = if a.span == e.span {
        b
    } else {
        a
    };
    let literal = char_literal(value)?;
    let c = value as u8 as char;
    // An ordering is a character range only at the ends of one (`c >= #char "a"`); elsewhere
    // (`byte > 88`) it is more likely a binary field.
    let range_end =
        c.is_ascii_digit() || matches!(c, 'a' | 'z' | 'A' | 'Z' | 'f' | 'F' | ' ' | '~');

    match op {
        BinOp::Eq | BinOp::Ne => {}
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge if range_end => {}
        _ => return None,
    }

    if !from_text(cx, ancestors, text_bytes, other) {
        return None;
    }

    Some(literal)
}

/// `e` is a byte of a `string`: `text[i]`, `text.data[i]`, a local set from one, or the
/// iteration variable of a `for` over a string. Other bytes may be table entries or binary
/// fields, where a character would mislead.
fn from_text(cx: &Cx, ancestors: &[Node], text_bytes: &[EntityId], e: &Expr) -> bool {
    let e = uncast(e);

    match &e.kind {
        E::Index(..) => string_index(cx, e),
        E::Ident(name) => {
            if cx.entities(e.span).iter().any(|v| text_bytes.contains(v)) {
                return true;
            }

            ancestors.iter().rev().any(|n| {
                matches!(n, Node::Stmt(s) if matches!(&s.kind, S::For(f)
                    if !f.by_pointer
                        && f.it.as_ref().map_or("it", |i| i.name.as_str()) == name.as_str()
                        && matches!(&f.over, ForOver::Collection(c) if is_string(cx, c))))
            })
        }
        _ => false,
    }
}

/// `text[i]` or `text.data[i]` with `text` a `string`.
fn string_index(cx: &Cx, e: &Expr) -> bool {
    let E::Index(base, _) = &e.kind else {
        return false;
    };

    match &base.kind {
        E::Member(inner, m) if m.name.as_str() == "data" => is_string(cx, inner),
        _ => is_string(cx, base),
    }
}

fn is_string(cx: &Cx, e: &Expr) -> bool {
    let Some(ty) = cx.ty(e) else {
        return false;
    };
    let types = &cx.compiler.ty.types;

    matches!(types.kind(types.repr_struct(ty)), TypeKind::String)
}

/// Locals declared `c := text[i];` (under casts) in the procedure.
fn text_bytes(cx: &Cx, stmts: &[Stmt]) -> Vec<EntityId> {
    let mut out = Vec::new();

    walk(stmts, &mut |n, _| {
        if let Some(S::Decl(d)) = n.stmt().map(|s| &s.kind)
            && d.kind == DeclKind::Var
            && let [name] = d.names.as_slice()
            && d.value.get().is_some_and(|v| string_index(cx, uncast(v)))
        {
            out.extend_from_slice(&cx.locals(name.span));
        }

        true
    });
    out
}

/// The value under any casts.
fn uncast(e: &Expr) -> &Expr {
    match &e.kind {
        E::Cast {
            value, ..
        } => uncast(value),
        _ => e,
    }
}

/// `#char` spelling of `value`: a printable character, a tab, a newline or a carriage return.
fn char_literal(value: f64) -> Option<String> {
    if value.fract() != 0.0 || !(0.0..127.0).contains(&value) {
        return None;
    }

    let c = value as u8 as char;
    let text = match c {
        '\t' => "\\t".to_string(),
        '\n' => "\\n".to_string(),
        '\r' => "\\r".to_string(),
        '"' | '\\' => format!("\\{c}"),
        ' '..='~' => c.to_string(),
        _ => return None,
    };

    Some(format!("{} \"{text}\"", jaic::lexicon::spelled::CHAR))
}

/// The spans of the procedures with a `@test` or `@bench` note, headers and bodies.
fn test_spans(cx: &Cx) -> Vec<jaic::source::Span> {
    cx.procs
        .iter()
        .filter(|p| {
            let notes = p
                .header
                .notes
                .iter()
                .chain(p.decl.iter().flat_map(|d| &d.notes));

            notes
                .map(|n| jaic::test_notes::test_or_bench(&n.text))
                .any(|found| found.is_some())
        })
        .map(|p| jaic::source::Span {
            start: p.header.span.start,
            end: p.body.span.end,
            file: p.header.span.file,
        })
        .collect()
}
