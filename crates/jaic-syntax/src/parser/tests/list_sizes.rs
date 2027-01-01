//! The tree is kept for as long as the program is checked, so its lists keep no spare room.
use super::*;

fn exact<T>(list: &Vec<T>, len: usize) {
    assert_eq!((list.len(), list.capacity()), (len, len));
}

#[test]
fn lists_are_kept_at_their_exact_size() {
    let stmts = parse(
        r"
f :: (a: int, b, c: int) -> int, bool, string {
    g(1, 2, 3);
    x := int.[1, 2, 3];
    a, b, c = 1, 2, 3;
    if x == {
        case 1, 2, 3; g(); g(); g();
        case 4; g();
        case; g();
    }
} @one

E :: enum { A; B; C; }
",
    );

    exact(&stmts, 2);

    let lit = proc_of(decl(&stmts[0]).value.get().expect("a value"));
    let body = &lit.body().expect("a body").stmts;

    exact(&lit.header.params, 3);
    exact(&lit.header.returns, 3);
    exact(body, 4);

    let StmtKind::Expr(call) = &body[0].kind else {
        panic!("a call");
    };
    let ExprKind::Call {
        args, ..
    } = &call.kind
    else {
        panic!("a call");
    };

    assert_eq!(args.len(), 3);

    let value = decl(&body[1]).value.get().expect("a value");
    let ExprKind::ArrayLit {
        elems, ..
    } = &value.kind
    else {
        panic!("an array literal");
    };

    assert_eq!(elems.len(), 3);

    let StmtKind::Assign {
        lhs,
        rhs,
        ..
    } = &body[2].kind
    else {
        panic!("an assignment");
    };

    exact(lhs, 3);
    exact(rhs, 3);

    let StmtKind::Switch(switch) = &body[3].kind else {
        panic!("a switch");
    };

    exact(&switch.cases, 3);
    exact(&switch.cases[0].values, 3);
    exact(&switch.cases[0].body, 3);

    let value = decl(&stmts[1]).value.get().expect("an enum");
    let ExprKind::Enum(lit) = &value.kind else {
        panic!("an enum");
    };

    exact(&lit.items, 3);
}
