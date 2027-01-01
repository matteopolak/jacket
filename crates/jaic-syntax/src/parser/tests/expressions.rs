//! Operators, casts, calls and directive primaries.
use super::{body_of, decl, value};
use crate::ast::*;
use crate::parser::parse_file;
use crate::source::FileId;

// -- expressions ----------------------------------------------------------------

/// `x := <expr>;` with every binary, unary and cast node parenthesized.
fn grouped(expr: &str) -> String {
    fn show(e: &Expr) -> String {
        match &e.kind {
            ExprKind::Binary(op, a, b) => {
                let text = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    BinOp::Rem => "%",
                    BinOp::BitAnd => "&",
                    BinOp::BitOr => "|",
                    BinOp::BitXor => "^",
                    BinOp::Shl => "<<",
                    BinOp::Shr => ">>",
                    BinOp::ShrLogical => ">>,logical",
                    BinOp::Rotl => "<<<",
                    BinOp::Rotr => ">>>",
                    BinOp::Eq => "==",
                    BinOp::Ne => "!=",
                    BinOp::Lt => "<",
                    BinOp::Le => "<=",
                    BinOp::Gt => ">",
                    BinOp::Ge => ">=",
                    BinOp::And => "&&",
                    BinOp::Or => "||",
                };
                format!("({} {text} {})", show(a), show(b))
            }
            ExprKind::Unary(op, a) => {
                let text = match op {
                    UnOp::Neg => "-",
                    UnOp::Not => "!",
                    UnOp::BitNot => "~",
                    UnOp::Star => "*",
                    _ => "?",
                };
                format!("({text}{})", show(a))
            }
            ExprKind::Cast {
                ty,
                value,
                ..
            } => {
                let ty = ty
                    .as_ref()
                    .map_or("xx".to_string(), |t| format!("cast {}", show(t)));
                format!("({ty} {})", show(value))
            }
            ExprKind::Ident(name, _) => name.as_str().to_string(),
            ExprKind::Int(v, ..) => v.get().to_string(),
            ExprKind::Member(base, field, _) => format!("{}.{}", show(base), field.name.as_str()),
            other => format!("{other:?}"),
        }
    }

    show(&value(&format!("x := {expr};")))
}

#[test]
fn binary_precedence() {
    // Loosest to tightest: `||`, `&&`, `== !=`, `< <= > >=`, `+ -`, `%`, `* /`, then the
    // bitwise and shift operators on one level.
    assert_eq!(
        grouped("a || b && c == d < e + f % g * h & i"),
        "(a || (b && (c == (d < (e + (f % (g * (h & i))))))))"
    );
    assert_eq!(
        grouped("a & b * c % d + e < f == g && h || i"),
        "((((((((a & b) * c) % d) + e) < f) == g) && h) || i)"
    );

    // Every level is left associative.
    for (src, want) in [
        ("a - b - c", "((a - b) - c)"),
        ("a / b * c", "((a / b) * c)"),
        ("a << b << c", "((a << b) << c)"),
        ("a || b || c", "((a || b) || c)"),
    ] {
        assert_eq!(grouped(src), want, "{src}");
    }
}

#[test]
fn binary_operators_group_by_jai_precedence() {
    // The comment on each line is the value the grouping gives.
    for (src, want) in [
        ("1 << 2 + 3", "((1 << 2) + 3)"),            // 7
        ("8 >> 1 + 1", "((8 >> 1) + 1)"),            // 5
        ("1 << 2 * 3", "((1 << 2) * 3)"),            // 12
        ("10 % 3 * 2", "(10 % (3 * 2))"),            // 4
        ("1 | 2 & 4", "((1 | 2) & 4)"),              // 0
        ("1 + 2 * 3 << 1", "(1 + (2 * (3 << 1)))"),  // 13
        ("1 << 1 << 2", "((1 << 1) << 2)"),          // 8
        ("0x0F & 0x33 == 0x03", "((15 & 51) == 3)"), // true
    ] {
        assert_eq!(grouped(src), want, "{src}");
    }
}

#[test]
fn bitwise_and_shift_operators_share_a_level() {
    for (src, want) in [
        ("a << b | c", "((a << b) | c)"),
        ("a | b << c", "((a | b) << c)"),
        ("a & b | c", "((a & b) | c)"),
        ("a | b & c", "((a | b) & c)"),
        ("a ^ b & c", "((a ^ b) & c)"),
        ("a >> b & c", "((a >> b) & c)"),
        ("a <<< b | c", "((a <<< b) | c)"),
        ("a & b + c", "((a & b) + c)"),
        ("a + b & c", "(a + (b & c))"),
        ("a * b >> c", "(a * (b >> c))"),
    ] {
        assert_eq!(grouped(src), want, "{src}");
    }
}

#[test]
fn remainder_sits_between_multiplication_and_addition() {
    for (src, want) in [
        ("t - c % t", "(t - (c % t))"),
        ("c % t + 1", "((c % t) + 1)"),
        ("a % b * c", "(a % (b * c))"),
        ("a * b % c", "((a * b) % c)"),
        ("a % b / c", "(a % (b / c))"),
        ("a / b % c", "((a / b) % c)"),
        ("i % 2 == 0", "((i % 2) == 0)"),
    ] {
        assert_eq!(grouped(src), want, "{src}");
    }
}

#[test]
fn prefix_operators_bind_tighter_than_binary_ones() {
    for (src, want) in [
        ("-a & b", "((-a) & b)"),
        ("~a & b", "((~a) & b)"),
        ("-s >> 63", "((-s) >> 63)"),
        ("!a && b", "((!a) && b)"),
        ("-a.b * c", "((-a.b) * c)"),
        ("*a.b", "(*a.b)"),
        ("cast(u8) a & b + c", "((cast u8 (a & b)) + c)"),
        ("xx a | b == c", "((xx (a | b)) == c)"),
        ("a * cast(u8) b << c", "(a * (cast u8 (b << c)))"),
        ("cast(u32) b << 4 | 1", "(cast u32 ((b << 4) | 1))"),
    ] {
        assert_eq!(grouped(src), want, "{src}");
    }
}

/// The operator at the top of `x := <expr>;`, and whether its left operand is a cast.
fn top_op(src: &str) -> (BinOp, bool) {
    let ExprKind::Binary(op, lhs, _) = value(src).kind else {
        panic!("{src}: not a binary expression")
    };
    (op, matches!(lhs.kind, ExprKind::Cast { .. }))
}

/// The binary operator directly inside the cast of `x := <cast>;`.
fn cast_value_op(src: &str) -> Option<BinOp> {
    let ExprKind::Cast {
        value: inner, ..
    } = value(src).kind
    else {
        panic!("{src}: not a cast")
    };

    match inner.kind {
        ExprKind::Binary(op, ..) => Some(op),
        _ => None,
    }
}

#[test]
fn prefix_cast_takes_bitwise_and_shift_operators() {
    // Bitwise and shift operators continue the cast's value, for `cast(T)`, its flagged
    // form and `xx`.
    for (src, op) in [
        ("x := cast(float) (h >> 16) & 0xFF;", BinOp::BitAnd),
        ("x := cast(u64) p | TAG;", BinOp::BitOr),
        ("x := cast(int) turn ^ 1;", BinOp::BitXor),
        ("x := cast(u32) a << 16;", BinOp::Shl),
        ("x := cast(s32) v >> 6;", BinOp::Shr),
        ("x := cast(s32) v >>,logical 6;", BinOp::ShrLogical),
        ("x := cast(u32) v <<< 3;", BinOp::Rotl),
        ("x := cast,no_check(u16) a << 4;", BinOp::Shl),
        ("x := xx (ch | MARK) & MASK;", BinOp::BitAnd),
        ("x := xx a1 | h1;", BinOp::BitOr),
    ] {
        assert_eq!(cast_value_op(src), Some(op), "{src}");
    }

    // They share one level, left associative: `a << 16 | b` is `(a << 16) | b`.
    assert_eq!(
        cast_value_op("x := cast(u32) a << 16 | b;"),
        Some(BinOp::BitOr)
    );

    // Arithmetic, comparison and logical operators apply to the cast's result.
    for (src, op) in [
        ("x := cast(*u8) p + offset;", BinOp::Add),
        ("x := cast(s64) p - cast(s64) q;", BinOp::Sub),
        ("x := cast(float) w * scale;", BinOp::Mul),
        ("x := cast(float) a / b;", BinOp::Div),
        ("x := cast(int) a % b;", BinOp::Rem),
        ("x := cast(u8) a == b;", BinOp::Eq),
        ("x := cast(int) a < b;", BinOp::Lt),
        ("x := cast(bool) a && b;", BinOp::And),
        ("x := cast(bool) a || b;", BinOp::Or),
        ("x := xx a + b;", BinOp::Add),
    ] {
        assert_eq!(top_op(src), (op, true), "{src}");
    }

    // A bitwise operator after the cast's value still stops at the next arithmetic one:
    // `cast(T) a & b + c` adds `c` to the cast.
    let ExprKind::Binary(BinOp::Add, lhs, _) = value("x := cast(u8) a & b + c;").kind else {
        panic!("expected an addition")
    };

    assert!(matches!(lhs.kind, ExprKind::Cast { ref value, .. }
        if matches!(value.kind, ExprKind::Binary(BinOp::BitAnd, ..))));
    // Postfix operators bind before the cast; a parenthesized cast or the call form
    // ends it.
    assert_eq!(cast_value_op("x := cast(float) s.width;"), None);
    assert_eq!(
        cast_value_op("x := cast(s32) xs[2] & 0xffff;"),
        Some(BinOp::BitAnd)
    );
    assert_eq!(
        cast_value_op("x := cast(float) f(a) << 1;"),
        Some(BinOp::Shl)
    );
    assert_eq!(top_op("x := (cast(u32) a) << 16;"), (BinOp::Shl, true));
    assert_eq!(top_op("x := cast(u32, a) << 16;"), (BinOp::Shl, true));
}

/// A prefix operator before a cast applies to the whole cast, and the cast takes the shift after
/// its operand: `~cast(u64) 0 << n` is `~(cast(u64) (0 << n))`.
#[test]
fn a_prefix_operator_before_a_cast_takes_the_casts_shift() {
    for (src, op) in [
        ("x := ~cast(u64) 0 << n;", UnOp::BitNot),
        ("x := -cast(s32) 1 << n;", UnOp::Neg),
        ("x := !cast(bool) a & b;", UnOp::Not),
    ] {
        let ExprKind::Unary(found, inner) = value(src).kind else {
            panic!("expected a prefix operator: {src}")
        };

        assert_eq!(found, op, "{src}");
        assert!(
            matches!(&inner.kind, ExprKind::Cast { value, .. }
                if matches!(value.kind, ExprKind::Binary(..))),
            "{src}"
        );
    }

    // Parentheses around the cast move the shift outside it.
    assert!(matches!(
        value("x := (~cast(u64) 0) << n;").kind,
        ExprKind::Binary(BinOp::Shl, ..)
    ));
}

#[test]
fn unary_and_cast_forms() {
    assert!(matches!(
        value("x := -a.b;").kind,
        ExprKind::Unary(UnOp::Neg, _)
    ));
    let ExprKind::Cast {
        ty,
        flags,
        ..
    } = value("x := cast,no_check(s8) y;").kind
    else {
        panic!()
    };

    assert!(ty.is_some() && flags.no_check);
    assert!(matches!(
        value("x := xx y;").kind,
        ExprKind::Cast {
            ty: None,
            ..
        }
    ));
    assert!(
        matches!(value("x := xx,trunc y;").kind, ExprKind::Cast { ty: None, flags, .. } if flags.truncate)
    );
    assert!(matches!(
        value("x := y.(u64);").kind,
        ExprKind::Cast {
            ty: Some(_),
            ..
        }
    ));
    assert!(matches!(
        value("x := cast(u8, y).z;").kind,
        ExprKind::Member(..)
    ));
    // `cast` binds tighter than a following binary operator.
    assert!(
        matches!(value("x := cast(float) a + b;").kind, ExprKind::Binary(BinOp::Add, lhs, _) if matches!(lhs.kind, ExprKind::Cast { .. }))
    );
}

#[test]
fn postfix_cast_flags_are_the_prefix_ones() {
    let ExprKind::Cast {
        flags, ..
    } = value("x := y.(u8, trunc, no_check);").kind
    else {
        panic!()
    };

    assert!(flags.truncate && flags.no_check && !flags.force);

    for (src, message) in [
        ("x := y.(u8, nochek);", "expected a cast modifier"),
        ("x := y.(u8, trunc, truncate);", "already set"),
        ("x := y.(u8, force, force);", "already set"),
    ] {
        let error = parse_file(FileId(0), src).unwrap_err();

        assert!(error.message.contains(message), "{src}: {}", error.message);
    }
}

#[test]
fn ifx_forms() {
    let ExprKind::Ifx {
        then_value,
        else_value,
        is_static,
        ..
    } = value("x := ifx c then a else b;").kind
    else {
        panic!()
    };

    assert!(then_value.is_some() && else_value.is_some() && !is_static);
    assert!(matches!(
        value("x := ifx c a else b;").kind,
        ExprKind::Ifx {
            then_value: Some(_),
            else_value: Some(_),
            ..
        }
    ));
    assert!(matches!(
        value("x := ifx c else b;").kind,
        ExprKind::Ifx {
            then_value: None,
            else_value: Some(_),
            ..
        }
    ));
    assert!(matches!(
        value("x := ifx c then a;").kind,
        ExprKind::Ifx {
            then_value: Some(_),
            else_value: None,
            ..
        }
    ));
    assert!(matches!(
        value("x := #ifx c then a else b;").kind,
        ExprKind::Ifx {
            is_static: true,
            ..
        }
    ));
    // Inside an argument list the ifx ends at the comma.
    let ExprKind::Call {
        args, ..
    } = value("x := f(ifx c then 1 else 2, 3);").kind
    else {
        panic!()
    };

    assert_eq!(args.len(), 2);
}

#[test]
fn call_arguments() {
    let ExprKind::Call {
        args,
        hint,
        ..
    } = value("x := inline f(a, n = 1, ..rest,, allocator = temp);").kind
    else {
        panic!()
    };

    assert_eq!(hint, CallHint::Inline);
    assert_eq!(args.len(), 4);
    assert!(args[1].name.is_some() && !args[1].context);
    assert!(args[2].spread);
    assert!(args[3].context);
}

/// A trailing comma may close the ordinary arguments before `,,`, as in a call written one
/// argument per line.
#[test]
fn trailing_comma_before_context_arguments() {
    let ExprKind::Call {
        args, ..
    } = value("x := f(\n    a,\n    n = 1,\n,, allocator = temp);").kind
    else {
        panic!()
    };

    assert_eq!(args.len(), 3);
    assert!(!args[0].context && !args[1].context);
    assert!(args[2].context);
}

#[test]
fn here_string_argument_in_call() {
    let stmts = body_of("print(#string END\nhello\nEND, 7);\ns := #string END\nraw\nEND\ny := 1;");

    assert_eq!(stmts.len(), 3);
    let StmtKind::Expr(Expr {
        kind: ExprKind::Call {
            args, ..
        },
        ..
    }) = &stmts[0].kind
    else {
        panic!()
    };

    assert!(matches!(&args[0].value.kind, ExprKind::Str(s) if &**s == b"hello\n"));
    // A here-string ends its statement without a semicolon.
    assert!(matches!(
        decl(&stmts[1]).value.get().unwrap().kind,
        ExprKind::Str(_)
    ));
}

#[test]
fn inferred_members_and_directive_primaries() {
    assert!(matches!(
        value("x := .FOO;").kind,
        ExprKind::InferredMember(_)
    ));
    assert!(matches!(
        value("x := #char \"a\";").kind,
        ExprKind::Char(97)
    ));
    assert!(matches!(
        value("x := #run,stallable f();").kind,
        ExprKind::Run { .. }
    ));
    assert!(matches!(
        value("x := #run { a(); };").kind,
        ExprKind::Run { .. }
    ));
    assert!(matches!(
        value("x := #code a + b;").kind,
        ExprKind::Code(_, false)
    ));
    assert!(matches!(
        value("x := #location(y);").kind,
        ExprKind::Location(Some(_))
    ));
    assert!(matches!(
        value("x := #bake_arguments f(a = 1);").kind,
        ExprKind::Bake {
            kind: crate::ast::BakeKind::Arguments,
            ..
        }
    ));
    assert!(matches!(
        value("x := #dynamic_specialize P(n = 1);").kind,
        ExprKind::Bake {
            kind: crate::ast::BakeKind::DynamicSpecialize,
            ..
        }
    ));
    assert!(matches!(
        value("x := #exists(foo);").kind,
        ExprKind::Exists(_, None)
    ));
    assert!(matches!(
        value("x := #asm { mov.q rax, 1; };").kind,
        ExprKind::Asm(_)
    ));
    assert!(matches!(
        value("L :: #system_library \"libc\";").kind,
        ExprKind::UnknownDirective(d) if d.operand.is_some()
    ));
    // Flags before the operand may be spaced out (Pixel_Maker's Metal bindings).
    let ExprKind::UnknownDirective(directive) =
        value("Metal :: #library, system, link_always \"Metal\";").kind
    else {
        panic!("expected #library");
    };

    assert_eq!(
        directive
            .flags
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["system", "link_always"]
    );
    assert!(matches!(value("x := `y;").kind, ExprKind::Backtick(_)));
    let ExprKind::Insert(insert) = value("x := #insert,scope(s) code;").kind else {
        panic!()
    };

    assert!(insert.scope.is_some());
}

#[test]
fn directive_comma_is_a_flag_only_when_it_hugs_the_directive() {
    // `#file, x` has two arguments; `#run,stallable` has a flag.
    let ExprKind::Call {
        args, ..
    } = value("x := f(#file, y);").kind
    else {
        panic!()
    };

    assert_eq!(args.len(), 2);
    let ExprKind::Call {
        args, ..
    } = value("x := f(cast(*#Context, y), z);").kind
    else {
        panic!()
    };

    assert_eq!(args.len(), 2);
}

#[test]
fn run_operand_is_a_full_expression() {
    assert!(
        matches!(value("N :: #run f() + 1;").kind, ExprKind::Run { body, .. } if matches!(&*body, RunBody::Expr(Expr { kind: ExprKind::Binary(..), .. })))
    );
}

#[test]
fn parentheses_are_recorded_on_the_expression_they_enclose() {
    let ExprKind::Binary(_, a, b) = value("x := (a + b) * c;").kind else {
        panic!()
    };

    assert!(a.parenthesized() && !b.parenthesized());
    // The parentheses of a call are not a group around an expression.
    let ExprKind::Call {
        args, ..
    } = value("x := f(a, (b));").kind
    else {
        panic!()
    };

    assert!(!args[0].value.parenthesized() && args[1].value.parenthesized());
    assert!(value("x := ((a));").parenthesized());
    assert!(!value("x := a;").parenthesized());
    // The span still leaves the parentheses out; `parens` and the extent take them in.
    let src = "x := (a + b);";
    let e = value(src);

    assert_eq!(&src[e.span.start as usize..e.span.end as usize], "a + b");
    assert!(e.parenthesized());
    let parens = e.outer_span();

    assert_eq!(&src[parens.start as usize..parens.end as usize], "(a + b)");
    let src = "x := ((a)) * c;";
    let ExprKind::Binary(_, a, _) = value(src).kind else {
        panic!()
    };

    assert!(a.parenthesized());
    let parens = a.outer_span();

    assert_eq!(&src[parens.start as usize..parens.end as usize], "((a))");
    // A node whose span stops inside a parenthesis gets it back from its operands.
    let src = "x := (a + b) * (c);";
    let e = value(src);

    assert_ne!(
        &src[e.span.start as usize..e.span.end as usize],
        "(a + b) * (c)"
    );
    let whole = e.extent();

    assert_eq!(
        &src[whole.start as usize..whole.end as usize],
        "(a + b) * (c)"
    );
}

#[test]
fn numeric_literals_record_how_they_were_written() {
    let int = |src: &str| match value(src).kind {
        ExprKind::Int(_, spelling) => spelling,
        other => panic!("{other:?}"),
    };
    let float = |src: &str| match value(src).kind {
        ExprKind::Float(_, spelling) => spelling,
        other => panic!("{other:?}"),
    };

    assert_eq!(int("x := 255;"), Spelling::Decimal);
    assert_eq!(int("x := 0xff;"), Spelling::Radix);
    assert_eq!(int("x := 0B101;"), Spelling::Radix);
    assert_eq!(float("x := 1.5;"), Spelling::Fractional);
    assert_eq!(float("x := .5;"), Spelling::Fractional);
    assert_eq!(float("x := 1e9;"), Spelling::Decimal);
    assert_eq!(float("x := 0h3f800000;"), Spelling::Radix);
    // The precision travels with the literal.
    let ExprKind::Float(float, _) = value("x := 1.12345678;").kind else {
        panic!()
    };

    assert_ne!(
        float.precision(),
        crate::lexer::FloatLiteralPrecision::Float32
    );
}

// -- declarations ---------------------------------------------------------------

#[test]
fn atomic_expressions_need_no_parentheses() {
    for src in [
        "x",
        "a.b",
        "f(1, g(2))",
        "\"text\"",
        "42",
        "a.b(c)",
        "xs[0]",
        "f(a)(b)",
        "a.b(c).d",
        "xs[i + 1].x",
    ] {
        assert!(value(&format!("x := {src};")).is_atomic(), "{src}");
    }

    for src in [
        "x + 1",
        "f(1) + g(2)",
        "-x",
        "(a).b",
        "(f)(a)",
        "(xs)[0]",
        "a.*",
        "cast(s32) x",
    ] {
        assert!(!value(&format!("x := {src};")).is_atomic(), "{src}");
    }
}

#[test]
fn a_written_expression_with_parentheses_reads_as_a_unit() {
    for src in [
        "(a).b",
        "(f)(a)",
        "(xs)[0]",
        "(a + b)",
        "(a + b).c",
        "a.b(c)",
    ] {
        assert!(value(&format!("x := {src};")).is_atomic_written(), "{src}");
    }

    for src in ["x + 1", "(a) + 1", "-x", "a.*"] {
        assert!(!value(&format!("x := {src};")).is_atomic_written(), "{src}");
    }
}

#[test]
fn an_indexing_operator_is_a_name_like_any_other_operator() {
    for (src, want) in [
        ("X.operator +", "X.operator+"),
        ("X.operator []", "X.operator[]"),
        ("X.operator []=", "X.operator[]="),
        ("X.operator *[]", "X.operator*[]"),
        ("operator *[]", "operator*[]"),
    ] {
        assert_eq!(grouped(src), want, "{src}");
    }
}

#[test]
fn an_unclosed_bracket_with_commas_is_a_literal() {
    for (src, message) in [
        ("x := [1, 2;", "`]` in array literal"),
        ("x := [f(a, b), 2;", "`]` in array literal"),
        ("x : [4 int;", "after array size"),
        ("x : [N int = .[1, 2];", "after array size"),
    ] {
        let error = parse_file(FileId(0), &format!("f :: () {{ {src} }}")).unwrap_err();

        assert!(error.message.contains(message), "{src}: {}", error.message);
    }
}

#[test]
fn an_else_without_an_if_says_so() {
    for src in ["if a { else {} }", "if a {} ; else x();"] {
        let error = parse_file(FileId(0), &format!("f :: () {{ {src} }}")).unwrap_err();

        assert!(
            error.message.contains("`else` without an `if`"),
            "{src}: {}",
            error.message
        );
    }
}
