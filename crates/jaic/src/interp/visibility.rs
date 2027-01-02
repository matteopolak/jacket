//! Which variables of a procedure a stopped statement sees, for both debuggers.
use crate::ir::FuncDebug;

/// The variables a statement at `loc` (file, line, column) sees, as indexes of `debug.vars` in
/// the order a Variables view lists them: parameters first, then locals by declaration. A local
/// not yet declared there is left out, and a name in an inner scope hides an outer one. `locs`
/// are the procedure's statements as (file, line, column, scope).
pub fn shown_at(
    debug: &FuncDebug,
    locs: &[(u32, u32, u32, u32)],
    loc: (u32, u32, u32),
) -> Vec<usize> {
    let scope = locs
        .iter()
        .filter(|&&(file, line, ..)| (file, line) == (loc.0, loc.1))
        .fold(
            None,
            |best: Option<(u32, u32)>, &(_, _, col, scope)| match best {
                Some((c, _)) if c == loc.2 && col != loc.2 => best,
                _ => Some((col, scope)),
            },
        )
        .map_or(0, |(_, scope)| scope);
    // The scope and its enclosing ones, innermost first.
    let mut chain = vec![scope];

    while let Some(&last) = chain.last() {
        let parent = debug.scopes.get(last as usize).map_or(0, |s| s.parent);

        if parent == last || chain.len() > debug.scopes.len() {
            break;
        }

        chain.push(parent);
    }

    let mut visible: Vec<(usize, usize)> = debug
        .vars
        .iter()
        .enumerate()
        .filter_map(|(at, v)| {
            let rank = chain.iter().position(|&s| s == v.scope)?;
            // On its own declaration a local has no value yet. One of another file is shown
            // wherever its scope is, which starts at the declaration.
            let declared = v.arg > 0 || v.file != loc.0 || (v.line, v.col) < (loc.1, loc.2);

            declared.then_some((rank, at))
        })
        .collect();

    // Innermost scope first, then the latest declaration.
    visible.sort_by_key(|&(rank, at)| {
        (
            rank,
            std::cmp::Reverse((debug.vars[at].line, debug.vars[at].col)),
        )
    });

    let mut names: Vec<&str> = Vec::new();
    let mut shown: Vec<usize> = Vec::new();

    for (_, at) in visible {
        let name = debug.vars[at].name.as_str();

        if !names.contains(&name) {
            names.push(name);
            shown.push(at);
        }
    }

    shown.sort_by_key(|&at| {
        let v = &debug.vars[at];

        (
            v.arg == 0,
            if v.arg > 0 {
                v.arg
            } else {
                0
            },
            v.line,
            v.col,
        )
    });

    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{DebugScope, DebugVar, Val};

    fn var(name: &str, arg: u32, scope: u32, line: u32, col: u32) -> DebugVar {
        DebugVar {
            name: name.into(),
            ty: 0,
            addr: Val(0),
            indirect: false,
            arg,
            scope,
            lends: false,
            file: 0,
            line,
            col,
        }
    }

    /// `f :: (a) { x := 1;  { x := 2;  y := x; }  z := 3; }`, one statement to a line from 2.
    #[test]
    fn a_local_is_seen_only_after_its_declaration_and_an_inner_name_hides_an_outer_one() {
        let scope = |parent, line| DebugScope {
            parent,
            line,
            col: 1,
        };
        let debug = FuncDebug {
            scopes: vec![scope(0, 1), scope(0, 3)],
            vars: vec![
                var("a", 1, 0, 1, 1),
                var("x", 0, 0, 2, 5),
                var("x", 0, 1, 3, 9),
                var("y", 0, 1, 4, 9),
                var("z", 0, 0, 6, 5),
            ],
            ..FuncDebug::default()
        };
        let locs = [
            (0, 2, 5, 0),
            (0, 3, 9, 1),
            (0, 4, 9, 1),
            (0, 6, 5, 0),
            (0, 7, 1, 0),
        ];
        let at = |line, col| shown_at(&debug, &locs, (0, line, col));

        // Stopped on a declaration, the variable has no value yet.
        assert_eq!(at(2, 5), [0]);
        assert_eq!(at(3, 9), [0, 1]);
        assert_eq!(at(4, 9), [0, 2]);
        assert_eq!(at(6, 5), [0, 1]);
        assert_eq!(at(7, 1), [0, 1, 4]);
    }
}
