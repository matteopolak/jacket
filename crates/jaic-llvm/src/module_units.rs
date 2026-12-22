//! Dividing a program among modules so that an edit changes few of them (`-module_units`).
//!
//! `partition.rs` divides by size, for the shortest build and the fastest code: an edit that
//! makes one function longer may move others between modules. Here a function belongs to the
//! source folder it is written in, whatever its size, so the division only follows what refers to
//! what. Each module then holds, before the optimizer, all of what its object is made from
//! (`object_cache.rs`), and the object is made again only when that changed.
//!
//! - **A unit is a source folder**: a library module, the program's own folder, each folder below
//!   it. The code that runs only on failure is one more unit, built without optimization, and the
//!   data more than one unit uses is another, which holds no code.
//! - **A function every caller of which is in one other unit belongs to that unit.** It stays
//!   internal there, so the optimizer inlines a function with one caller and specializes one with
//!   few, as it does in a program built whole. An instance of a polymorphic procedure of the
//!   library mostly has its callers in the program.
//! - **A small function another unit calls is copied into the caller's**, as `partition.rs` does,
//!   but by a rule about that function alone: how large it is and how many copies away from the
//!   unit's own code it is called. A budget for the unit would let an edit to one function
//!   decide whether another is copied.
//!
//! Every choice follows the functions' keys and paths, never their numbers, and does not ask
//! whether objects are kept: a build with nothing kept divides a program the same way.
use jaic::fxhash::HashMap;
use jaic::ir::{InlineHint, Linkage, Program};

use crate::lower::Plan;
use crate::partition::{Graph, NONE, canonical_order, is_constant_data, reach_of_symbols};

/// IR instructions in a function up to which a unit that calls it may hold a copy.
const COPY_MAX: usize = 100;

/// Rounds of moving functions to their callers' unit. Each round moves what the one before made
/// movable, one call further from the unit's own code; the cap only bounds a cycle of moves.
const MOVE_ROUNDS: usize = 16;

/// How many copies away from its own code a unit still copies functions, each step halving the
/// size it copies.
const COPY_DEPTH: usize = 4;

/// Divides `program` into its source folders.
pub(crate) fn plan(program: &Program, graph: &Graph) -> Plan {
    let nf = program.funcs.len();
    let nodes = nf + program.globals.len();
    let hot = |n: usize| graph.live[n] && !graph.cold[n];
    let order = canonical_order(program);

    // The folders that have hot code, in the order of their paths.
    let folder = |i: usize| -> &str {
        let file = program.funcs[i].as_ref().map_or(0, |f| f.source_file);
        let path = program
            .file_paths
            .get(file as usize)
            .map_or("", String::as_str);

        path.rfind(['/', '\\']).map_or("", |at| &path[..at])
    };
    let mut folders: Vec<&str> = (0..nf).filter(|&i| hot(i)).map(folder).collect();

    folders.sort_unstable();
    folders.dedup();

    let number: HashMap<&str, u32> = folders.iter().copied().zip(0..).collect();
    let data_unit = folders.len() as u32;
    let mut owner = vec![NONE; nodes];

    for i in (0..nf).filter(|&i| hot(i)) {
        owner[i] = number[folder(i)];
    }

    let referrers = referrers(graph);

    move_to_callers(program, graph, &order, &referrers, &mut owner);
    place_data(graph, nf, data_unit, &order, &referrers, &mut owner);

    // Numbers without gaps: a folder all of whose code moved away has no unit.
    let mut used: Vec<u32> = (0..nodes).filter(|&n| hot(n)).map(|n| owner[n]).collect();

    used.sort_unstable();
    used.dedup();

    if used.is_empty() {
        used.push(0);
    }

    let hot_units = used.len();
    let cold_unit = (graph.cold_weight > 0).then_some(hot_units as u32);

    for n in 0..nodes {
        owner[n] = if hot(n) {
            used.binary_search(&owner[n]).unwrap_or(0) as u32
        } else if graph.live[n] {
            cold_unit.unwrap_or(0)
        } else {
            NONE
        };
    }

    let total = hot_units + usize::from(cold_unit.is_some());
    let (mut shared, need) = reach_of_symbols(program, graph, &owner, total);
    let mut imports: Vec<Vec<u32>> = Vec::with_capacity(total);

    for (unit, need) in need.iter().enumerate() {
        imports.push(if cold_unit == Some(unit as u32) {
            // Nothing optimizes this unit, so nothing would be inlined into it.
            Vec::new()
        } else {
            copies(
                program,
                graph,
                &order,
                need,
                unit as u32,
                &owner,
                &mut shared,
            )
        });
    }

    let global_imports = imports
        .iter()
        .map(|v| {
            v.iter()
                .filter(|&&n| n as usize >= nf)
                .map(|&n| n - nf as u32)
                .collect()
        })
        .collect();

    for v in &mut imports {
        v.retain(|&n| (n as usize) < nf);
    }

    let global_owner = owner.split_off(nf);
    let global_shared = shared.split_off(nf);

    Plan {
        func_owner: owner,
        global_owner,
        func_shared: shared,
        global_shared,
        imports,
        global_imports,
        cold_unit,
    }
}

/// The hot nodes that refer to each node, itself left out.
fn referrers(graph: &Graph) -> Vec<Vec<u32>> {
    let mut referrers: Vec<Vec<u32>> = vec![Vec::new(); graph.refs.len()];

    for (n, targets) in graph.refs.iter().enumerate() {
        if graph.live[n] && !graph.cold[n] {
            for &t in targets.iter().filter(|&&t| t as usize != n) {
                referrers[t as usize].push(n as u32);
            }
        }
    }

    referrers
}

/// Moves each function that only functions of one other unit refer to into that unit. One that
/// data points at stays: whoever reads the data may call it.
fn move_to_callers(
    program: &Program,
    graph: &Graph,
    order: &[u32],
    referrers: &[Vec<u32>],
    owner: &mut [u32],
) {
    let nf = program.funcs.len();
    let movable: Vec<usize> = order
        .iter()
        .map(|&n| n as usize)
        .filter(|&n| {
            n < nf
                && graph.live[n]
                && !graph.cold[n]
                && program.funcs[n]
                    .as_ref()
                    .is_some_and(|f| f.linkage == Linkage::Internal)
                && referrers[n].iter().all(|&r| (r as usize) < nf)
        })
        .collect();

    for _ in 0..MOVE_ROUNDS {
        let mut moved = false;

        for &n in &movable {
            let mut units = referrers[n].iter().map(|&r| owner[r as usize]);

            if let Some(first) = units.next()
                && first != owner[n]
                && units.all(|u| u == first)
            {
                owner[n] = first;
                moved = true;
            }
        }

        if !moved {
            break;
        }
    }
}

/// Puts each global in the unit whose code alone reaches it, through other globals as well, and
/// in `data_unit` when several do or the outside does.
fn place_data(
    graph: &Graph,
    nf: usize,
    data_unit: u32,
    order: &[u32],
    referrers: &[Vec<u32>],
    owner: &mut [u32],
) {
    let globals: Vec<usize> = order
        .iter()
        .map(|&n| n as usize)
        .filter(|&n| n >= nf && graph.live[n] && !graph.cold[n])
        .collect();

    // A global's unit only goes from none to one to `data_unit`, so this ends.
    loop {
        let mut changed = false;

        for &n in &globals {
            let before = owner[n];
            let mut unit = before;

            for from in referrers[n].iter().map(|&r| owner[r as usize]) {
                unit = match (unit, from) {
                    (unit, NONE) => unit,
                    (NONE, from) => from,
                    (unit, from) if unit == from => unit,
                    _ => data_unit,
                };
            }

            owner[n] = unit;
            changed |= unit != before;
        }

        if !changed {
            break;
        }
    }

    // What nothing in the program refers to is exported.
    for n in globals {
        if owner[n] == NONE {
            owner[n] = data_unit;
        }
    }
}

/// The functions and constants of other units that `unit` holds a copy of. What a copy refers to
/// is marked in `shared`: this unit now names it.
fn copies(
    program: &Program,
    graph: &Graph,
    order: &[u32],
    need: &[bool],
    unit: u32,
    owner: &[u32],
    shared: &mut [bool],
) -> Vec<u32> {
    let nf = program.funcs.len();
    let copied_at = |n: usize, depth: usize| -> bool {
        if graph.cold[n] {
            return false;
        }

        if n >= nf {
            return is_constant_data(&program.globals[n - nf]);
        }

        program.funcs[n].as_ref().is_some_and(|f| {
            f.linkage == Linkage::Internal
                && (f.inline == InlineHint::Always
                    || (f.inline == InlineHint::Default
                        && depth < COPY_DEPTH
                        && graph.weight[n] <= COPY_MAX >> depth))
        })
    };
    let mut copied = vec![false; owner.len()];
    let mut ring: Vec<u32> = order
        .iter()
        .copied()
        .filter(|&n| need[n as usize])
        .collect();
    let mut depth = 0;

    // Ring by ring outwards from the unit's own code, so each function is judged at the nearest
    // place it is called from.
    while !ring.is_empty() {
        let mut next: Vec<u32> = Vec::new();

        for n in ring {
            if copied[n as usize] || !copied_at(n as usize, depth) {
                continue;
            }

            copied[n as usize] = true;

            for &r in &graph.refs[n as usize] {
                if owner[r as usize] != unit {
                    shared[r as usize] = true;
                    next.push(r);
                }
            }
        }

        ring = next;
        depth += 1;
    }

    order
        .iter()
        .copied()
        .filter(|&n| copied[n as usize])
        .collect()
}
