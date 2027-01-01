//! Assigning arguments to parameter slots and the polymorphic-name helpers.
use super::count_hints::remove_extra_arguments;
use super::{CallArg, Slot};
use crate::ast::ExprKind as E;
use crate::diagnostics::Code;
use crate::sema::convert::Site;
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::{Compiler, Diagnostic, Result, Span, Sym, TypeId, ast, err};

/// C default argument promotions for variadic arguments.
pub(super) fn c_vararg_promote(
    c: &mut Compiler,
    f: &mut FnCtx,
    op: Operand,
    span: Span,
) -> Result<Operand> {
    let ty = op.ty();

    // A `float16` goes as a `double` too, which C's `printf` and `va_arg` can read.
    if ty == TypeId::F32 || c.ty.types.repr(ty) == TypeId::F16 {
        return c.convert(f, op, TypeId::F64, Site::opaque(span));
    }

    if let Some((bits, signed)) = c.ty.types.int_info(ty)
        && bits < 32
    {
        let target = if signed {
            TypeId::S32
        } else {
            TypeId::U32
        };
        return c.explicit_cast(f, op, target, ast::CastFlags::default(), span);
    }

    if ty == TypeId::BOOL {
        return c.explicit_cast(f, op, TypeId::S32, ast::CastFlags::default(), span);
    }

    Ok(op)
}

/// Polymorphic names introduced by a type pattern.
pub(in crate::sema) fn poly_names(expr: &ast::Expr) -> Vec<Sym> {
    let mut out = Vec::new();

    collect_poly_names(expr, &mut out);
    out
}

/// Adds the [`poly_names`] of `expr` to `out`.
fn collect_poly_names(expr: &ast::Expr, out: &mut Vec<Sym>) {
    fn walk(e: &ast::Expr, out: &mut Vec<Sym>) {
        match &e.kind {
            E::PolyVar {
                name, ..
            }
            | E::PolyRestricted {
                name, ..
            } => out.push(*name),
            E::Unary(_, x) => walk(x, out),
            E::ArrayType {
                size,
                elem,
            } => {
                if let ast::ArraySize::Fixed(n) = size {
                    walk(n, out);
                }

                walk(elem, out);
            }
            E::Call {
                args, ..
            } => args.iter().for_each(|a| walk(&a.value, out)),
            E::ProcType(h) => {
                h.params
                    .iter()
                    .filter_map(|p| p.ty.as_ref())
                    .for_each(|t| walk(t, out));
                h.returns
                    .iter()
                    .filter_map(|r| r.ty.as_ref())
                    .for_each(|t| walk(t, out));
            }
            _ => {}
        }
    }

    walk(expr, out);
}

/// Concrete type names and constructors constrain a pattern; binder names do not. A member of a
/// binder (`V.T`) is a concrete type once `V` is bound, so it counts like a named type.
pub(super) fn pattern_specificity(expr: &ast::Expr, variables: &[Sym]) -> u32 {
    match &expr.kind {
        E::Ident(name, _) if !variables.contains(name) => 1,
        E::PolyRestricted {
            ..
        }
        | E::Member(..) => 1,
        E::Unary(_, x) => 1 + pattern_specificity(x, variables),
        E::ArrayType {
            elem, ..
        } => 1 + pattern_specificity(elem, variables),
        E::Call {
            args, ..
        } => {
            1 + args
                .iter()
                .map(|a| pattern_specificity(&a.value, variables))
                .sum::<u32>()
        }
        E::ProcType(_) => 1,
        _ => 0,
    }
}

/// Map call arguments onto declared parameters.
/// Every `$T` binder in a header's parameter and result types.
pub(in crate::sema) fn header_poly_names(header: &ast::ProcHeader) -> Vec<Sym> {
    let mut names = Vec::new();

    for t in header
        .params
        .iter()
        .filter_map(|p| p.ty.as_ref())
        .chain(header.returns.iter().filter_map(|r| r.ty.as_ref()))
    {
        collect_poly_names(t, &mut names);
    }

    names
}

/// Whether a parameter of `header` gives a polymorphic type a shape (`*Signal($T)`, `[] $T`)
/// rather than taking any type (`$T`).
pub(in crate::sema) fn header_shapes_polymorphs(header: &ast::ProcHeader) -> bool {
    let variables = header_poly_names(header);

    if variables.is_empty() {
        return false;
    }

    header
        .params
        .iter()
        .filter_map(|p| p.ty.as_ref())
        .any(|t| !poly_names(t).is_empty() && pattern_specificity(t, &variables) > 0)
}

/// A named argument binding a polymorphic variable (`f(x, T = float64)`).
pub(super) fn is_poly_var_arg(params: &[ast::Param], arg: &CallArg, poly_vars: &[Sym]) -> bool {
    names_poly_var(
        params.iter().map(|p| p.name.map(|n| n.name)),
        arg,
        poly_vars,
    )
}

fn names_poly_var(
    mut names: impl Iterator<Item = Option<Sym>>,
    arg: &CallArg,
    poly_vars: &[Sym],
) -> bool {
    arg.name
        .map(|name| name.name)
        .is_some_and(|name| poly_vars.contains(&name) && !names.any(|n| n == Some(name)))
}

/// What slot assignment needs to know about one parameter: a declared one (`ast::Param`) or
/// one of a procedure type (a call through a procedure value, [`SlotParam`]).
pub(super) trait ParamShape {
    fn name(&self) -> Option<Sym>;

    /// A Jai variadic (`..T`), or the C ellipsis of a procedure value's type.
    fn variadic(&self) -> bool;

    /// Where the parameter is declared, when there is a declaration to point at.
    fn span(&self) -> Option<Span>;
}

impl ParamShape for ast::Param {
    fn name(&self) -> Option<Sym> {
        self.name.map(|n| n.name)
    }

    fn variadic(&self) -> bool {
        self.variadic
    }

    fn span(&self) -> Option<Span> {
        Some(self.span)
    }
}

/// A parameter of a procedure type, which has no declaration.
#[derive(Clone, Copy)]
pub(super) struct SlotParam {
    pub name: Option<Sym>,
    pub variadic: bool,
}

impl ParamShape for SlotParam {
    fn name(&self) -> Option<Sym> {
        self.name
    }

    fn variadic(&self) -> bool {
        self.variadic
    }

    fn span(&self) -> Option<Span> {
        None
    }
}

/// Assign each argument to a parameter. Positional arguments from the variadic parameter on,
/// and those after a named variadic argument (`v = a, b, c`), all go into its pack.
///
/// ```text
/// f :: (a: int, rest: ..int);   f(1, 2, 3)  ->  [Arg(0), Variadic([1, 2])]
/// ```
pub(super) fn assign_slots(
    params: &[impl ParamShape],
    args: &[CallArg],
    poly_vars: &[Sym],
    span: Span,
) -> Result<Vec<Slot>> {
    let mut slots: Vec<Option<Slot>> = vec![None; params.len()];
    let variadic_index = params.iter().position(ParamShape::variadic);
    let mut positional = 0usize;

    for (i, arg) in args.iter().enumerate() {
        if names_poly_var(params.iter().map(ParamShape::name), arg, poly_vars) {
            continue;
        }

        if let Some(written) = arg.name {
            let name = written.name;
            let Some(p) = params.iter().position(|p| p.name() == Some(name)) else {
                let names: Vec<&str> = params
                    .iter()
                    .filter_map(|p| p.name().map(Sym::as_str))
                    .collect();
                let mut d = Diagnostic::new(
                    Code::CallNoParameterNamed,
                    arg.span,
                    format!("no parameter named `{name}`"),
                );

                match crate::suggest::closest(name.as_str(), names.iter().copied()) {
                    Some(near) => {
                        // Only the name changes, not the value after it.
                        d = d.with_replacement(
                            format!("did you mean `{near}`?"),
                            written.span,
                            near,
                        );

                        if let Some(declared) = params
                            .iter()
                            .find(|p| p.name().map(Sym::as_str) == Some(near))
                            .and_then(ParamShape::span)
                        {
                            d = d.with_note(
                                declared,
                                format!("parameter `{near}` is declared here"),
                            );
                        }
                    }
                    None if names.is_empty() => {
                        d = d.with_help("this procedure has no named parameters");
                    }
                    None => {
                        d = d.with_help(format!(
                            "its parameters are {}",
                            names
                                .iter()
                                .map(|n| format!("`{n}`"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                }

                return Err(Box::new(d));
            };

            if slots[p].is_some() {
                return Err(Box::new(
                    Diagnostic::new(
                        Code::CallParameterGivenTwice,
                        arg.span,
                        format!("parameter `{name}` given twice"),
                    )
                    .with_help("remove one of the two arguments"),
                ));
            }

            if arg.spread && Some(p) != variadic_index {
                return Err(Box::new(spread_not_variadic(arg.span)));
            }

            slots[p] = Some(if arg.spread {
                Slot::Spread(i)
            } else if Some(p) == variadic_index {
                // `v = a, b, c`: later positional arguments extend the list.
                Slot::Variadic(vec![i])
            } else {
                Slot::Arg(i)
            });
            // Positional arguments after a named one continue from the next parameter.
            positional = if Some(p) == variadic_index {
                p
            } else {
                p + 1
            };

            continue;
        }

        while positional < params.len()
            && slots[positional].is_some()
            && Some(positional) != variadic_index
        {
            positional += 1;
        }

        if positional >= params.len() {
            let mut d = Diagnostic::new(
                Code::ArgumentCount,
                arg.span,
                format!("too many arguments: it takes at most {}", params.len()),
            )
            .with_label("this argument has no parameter");

            if let Some(remove) = remove_extra_arguments(args, i) {
                d = d.with_suggestion(remove);
            }

            return Err(Box::new(d));
        }

        if Some(positional) == variadic_index {
            match &mut slots[positional] {
                Some(Slot::Variadic(list)) => list.push(i),
                Some(Slot::Spread(first)) => {
                    slots[positional] = Some(Slot::Variadic(vec![*first, i]));
                }
                None => {
                    slots[positional] = Some(if arg.spread {
                        Slot::Spread(i)
                    } else {
                        Slot::Variadic(vec![i])
                    });
                }
                _ => {
                    return err(
                        Code::InternalError,
                        arg.span,
                        "variadic parameter already given",
                    );
                }
            }

            if arg.spread && positional + 1 < params.len() {
                positional += 1;
            }

            continue;
        }

        if arg.spread {
            return Err(Box::new(spread_not_variadic(arg.span)));
        }

        slots[positional] = Some(Slot::Arg(i));
        positional += 1;
    }

    let _ = span;

    Ok(slots
        .into_iter()
        .map(|s| s.unwrap_or(Slot::Default))
        .collect())
}

fn spread_not_variadic(span: Span) -> Diagnostic {
    Diagnostic::new(
        Code::SpreadNotVariadic,
        span,
        "`..` spreads into a variadic parameter, and this parameter is not one",
    )
    .with_help("pass the value without `..`")
}
