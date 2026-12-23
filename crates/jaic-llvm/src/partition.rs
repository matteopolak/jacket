//! Dividing a program among modules before the optimizer runs.
//!
//! Optimizing a large program as one LLVM module keeps the passes on one thread. Instead the
//! functions are grouped by who refers to them, each group is lowered into a module of its own,
//! and every module runs the whole pipeline and writes its own object file in parallel.
//!
//! Two things keep the machine code close to what one module would give:
//!
//! - A function or global that only its own module refers to stays internal there, so the
//!   interprocedural passes (single-caller inlining, argument promotion, constant propagation
//!   through parameters, dead code removal) still see all its uses. Functions are grouped so
//!   that most of them have all their callers in the same module: a function with a single
//!   referrer joins it, and only where a group would outgrow its share is the tree cut.
//! - A small function that a module calls but another module owns is defined in the caller's
//!   module too, as `available_externally`: the optimizer may inline it, and the copy is never
//!   written out. The functions that copy refers to become visible to the linker in turn.
//!   A function declared `inline` is always copied, whatever its size and the budget.
//!
//! What is lost compared to one module: calls to larger functions of other modules are not
//! inlined, nor optimized through their arguments, and constants stored in another module's
//! globals are not folded.

use jaic::fxhash::HashMap;
use jaic::ir::{Callee, Func, Inst, Linkage, Program, RelocTarget};

use crate::lower::Plan;

/// IR instructions in a function up to which another module may hold a copy of it for inlining.
const IMPORT_MAX: usize = 200;

/// Instructions of imported copies a module may hold, as a percentage of what it owns. Every
/// copy is optimized in each module that holds one and then discarded, so this is mostly what
/// splitting costs in CPU time; the copies chosen are the ones with the most callers per
/// instruction (`choose_imports`), which keeps the inlining that matters at a small budget.
const IMPORT_BUDGET_PERCENT: usize = 12;

/// Read-only globals up to this size are copied into the modules that read them.
const GLOBAL_IMPORT_MAX: u64 = 16 * 1024;

/// The owner of a node that is not lowered.
pub(crate) const NONE: u32 = u32::MAX;

/// Instructions in a function, counting each block's terminator.
pub(crate) fn func_weight(func: &Func) -> usize {
    func.blocks.iter().map(|b| b.insts.len() + 1).sum()
}

fn global_weight(g: &jaic::ir::Global) -> usize {
    g.init.len() / 64 + g.relocs.len() + 1
}

/// Whether each module that refers to the global gets a private copy of it instead of sharing
/// one: a read-only block of zeros with no pointers (the default value of a large type). The
/// optimizer turns a copy from it into a memset, and the copy is then deleted as unused, where
/// one shared definition would stay in the executable.
pub(crate) fn replicated(g: &jaic::ir::Global) -> bool {
    g.read_only && g.export.is_none() && g.relocs.is_empty() && g.init.iter().all(|&b| b == 0)
}

/// A plan that gives every function to the lightest of `units` modules (largest first) and
/// every global to module 0, with every symbol visible to the linker and nothing imported.
/// Only what the entry points reach has weight: what only compile-time execution made, which a
/// build that took its answers from a cache does not make, does not move anything.
pub(crate) fn flat(program: &Program, units: usize) -> Plan {
    let nf = program.funcs.len();
    let live = Graph::new(program, true).live;
    let mut order: Vec<usize> = (0..nf).collect();
    let weight = |i: usize| match &program.funcs[i] {
        Some(func) if live[i] => func_weight(func),
        _ => 0,
    };

    // Equal weights go by the function's key, not its number, so the same functions land in the
    // same unit however the program numbered them.
    order.sort_by_key(|&i| (std::cmp::Reverse(weight(i)), program.func_keys[i]));
    let mut load = vec![0usize; units];

    load[0] = (program.globals.iter().enumerate())
        .filter(|&(j, _)| live[nf + j])
        .map(|(_, g)| global_weight(g))
        .sum();
    let mut owner = vec![0u32; program.funcs.len()];

    for i in order {
        let unit = (0..units).min_by_key(|&u| load[u]).unwrap_or(0);

        owner[i] = unit as u32;
        load[unit] += weight(i);
    }

    Plan {
        func_owner: owner,
        global_owner: vec![0; program.globals.len()],
        func_shared: vec![true; program.funcs.len()],
        global_shared: vec![true; program.globals.len()],
        imports: vec![Vec::new(); units],
        global_imports: vec![Vec::new(); units],
        cold_unit: None,
    }
}

/// Everything a function refers to, as node numbers (functions first, then globals).
fn references(func: &Func, nf: usize, foreign_func: &[Option<u32>], out: &mut Vec<u32>) {
    out.clear();
    let foreign = |id: usize, out: &mut Vec<u32>| {
        if let Some(f) = foreign_func[id] {
            out.push(f);
        }
    };

    for block in &func.blocks {
        for inst in &block.insts {
            match inst {
                Inst::GlobalAddr {
                    global, ..
                } => out.push((nf + global.0 as usize) as u32),
                Inst::FuncAddr {
                    func, ..
                } => out.push(func.0),
                Inst::ForeignAddr {
                    foreign: id, ..
                } => foreign(id.0 as usize, out),
                Inst::Call(call) => match &call.callee {
                    Callee::Func(id) => out.push(id.0),
                    Callee::Foreign(id) => foreign(id.0 as usize, out),
                    Callee::Indirect(..) => {}
                },
                _ => {}
            }
        }
    }

    out.sort_unstable();
    out.dedup();
}

/// The reference graph of a program and which of its functions and globals are cold.
pub(crate) struct Graph {
    /// The weight of each node, and the nodes each one refers to (functions first, then globals).
    pub(crate) weight: Vec<usize>,
    pub(crate) refs: Vec<Vec<u32>>,
    /// Nodes the program's entry points reach (`classify`): the rest is not lowered.
    pub(crate) live: Vec<bool>,
    /// Nodes only reached through a cold function (`classify`).
    pub(crate) cold: Vec<bool>,
    /// IR instructions in the cold functions.
    pub(crate) cold_weight: usize,
}

impl Graph {
    /// The same graph with nothing cold.
    pub(crate) fn without_cold(mut self) -> Self {
        self.cold.fill(false);
        self.cold_weight = 0;
        self
    }

    /// `carve` false leaves every node hot.
    pub(crate) fn new(program: &Program, carve: bool) -> Self {
        let foreign_func = foreign_exports(program);
        let (weight, refs) = reference_graph(program, &foreign_func);
        let (live, cold) = if carve {
            classify(program, &refs)
        } else {
            (vec![true; refs.len()], vec![false; refs.len()])
        };
        let nf = program.funcs.len();
        let cold_weight = (0..nf)
            .filter(|&n| live[n] && cold[n])
            .map(|n| weight[n])
            .sum();

        Self {
            weight,
            refs,
            live,
            cold,
            cold_weight,
        }
    }
}

/// Which nodes are live and which are cold.
///
/// Live nodes are those the entry points (`#program_export`s, which include `main`, and the
/// check reporter that the backend calls itself) reach. The program also holds code only
/// compile-time execution ran; nothing refers to it and it is not lowered.
///
/// Cold nodes run only when something has gone wrong: those reached from a function declared
/// `@Cold` (or the check reporter, which every failed check calls) and not from the entry points
/// without passing through one. Being cold changes only how much work the compiler spends on a
/// node (`plan`), never what the program does.
fn classify(program: &Program, refs: &[Vec<u32>]) -> (Vec<bool>, Vec<bool>) {
    let nf = program.funcs.len();
    let nodes = refs.len();
    let mut entry = vec![false; nodes];

    for (i, func) in program.funcs.iter().enumerate() {
        if func.as_ref().is_some_and(|f| f.cold) {
            entry[i] = true;
        }
    }

    if let Some(id) = program.check_failed {
        entry[id.0 as usize] = true;
    }

    // Reach from `starts`, never stepping onto a cold function unless `through_entries`.
    let reach = |starts: &[u32], through_entries: bool| -> Vec<bool> {
        let mut seen = vec![false; nodes];
        let mut stack: Vec<u32> = starts.to_vec();

        for &s in starts {
            seen[s as usize] = true;
        }

        while let Some(n) = stack.pop() {
            for &t in &refs[n as usize] {
                if !seen[t as usize] && (through_entries || !entry[t as usize]) {
                    seen[t as usize] = true;
                    stack.push(t);
                }
            }
        }

        seen
    };
    let mut roots: Vec<u32> = Vec::new();

    for (i, func) in program.funcs.iter().enumerate() {
        if func
            .as_ref()
            .is_some_and(|f| matches!(f.linkage, Linkage::Export(_)))
        {
            roots.push(i as u32);
        }
    }

    for (j, g) in program.globals.iter().enumerate() {
        if g.export.is_some() {
            roots.push((nf + j) as u32);
        }
    }

    let hot = reach(&roots, false);
    let mut all = roots;

    all.extend((0..nodes as u32).filter(|&n| entry[n as usize]));
    let live = reach(&all, true);
    let cold = (0..nodes).map(|n| live[n] && !hot[n]).collect();

    (live, cold)
}

/// Divide `program` among `units` modules, and the cold part of it (if there is any) into one
/// more, `Plan::cold_unit`.
pub(crate) fn plan(program: &Program, graph: &Graph, units: usize) -> Plan {
    let nf = program.funcs.len();
    let nodes = nf + program.globals.len();
    let Graph {
        weight: full_weight,
        refs: full_refs,
        live,
        cold,
        cold_weight,
    } = graph;
    let cold_unit = (*cold_weight > 0).then_some(units as u32);
    let total_units = units + usize::from(cold_unit.is_some());

    // The hot part is divided on its own: dead and cold nodes drop out of the graph.
    let hot = |n: usize| live[n] && !cold[n];
    let weight: Vec<usize> = (0..nodes)
        .map(|n| {
            if hot(n) {
                full_weight[n]
            } else {
                0
            }
        })
        .collect();
    let refs: Vec<Vec<u32>> = (0..nodes)
        .map(|n| {
            if hot(n) {
                full_refs[n]
                    .iter()
                    .copied()
                    .filter(|&t| hot(t as usize))
                    .collect()
            } else {
                Vec::new()
            }
        })
        .collect();
    let by_rank = canonical_order(program);
    let mut rank = vec![0u32; nodes];

    for (r, &n) in by_rank.iter().enumerate() {
        rank[n as usize] = r as u32;
    }

    let (order, parent) = referrer_forest(&refs, &by_rank, &rank);
    let (group, group_weight) = cut_groups(&order, &parent, &weight, units);

    // Largest group first, each to the lightest module.
    let mut by_weight: Vec<u32> = (0..group_weight.len() as u32).collect();

    by_weight.sort_by_key(|&g| (std::cmp::Reverse(group_weight[g as usize]), g));
    let mut load = vec![0usize; units];
    let mut bin = vec![0u32; group_weight.len()];

    for g in by_weight {
        let unit = (0..units).min_by_key(|&u| load[u]).unwrap_or(0);

        bin[g as usize] = unit as u32;
        load[unit] += group_weight[g as usize];
    }

    let owner: Vec<u32> = (0..nodes)
        .map(|n| match cold_unit {
            _ if !live[n] => NONE,
            Some(unit) if cold[n] => unit,
            _ => bin[group[n] as usize],
        })
        .collect();
    let (weight, refs) = (full_weight, full_refs);
    let (mut shared, mut need) = reach_of_symbols(program, graph, &owner, total_units);
    let mut imports = choose_imports(
        program,
        (weight, refs, &rank),
        &owner,
        &mut shared,
        &mut need,
        (cold_unit, cold),
    );
    let global_imports: Vec<Vec<u32>> = imports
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

    Plan {
        global_imports,
        func_owner: owner[..nf].to_vec(),
        global_owner: owner[nf..].to_vec(),
        func_shared: shared[..nf].to_vec(),
        global_shared: shared[nf..].to_vec(),
        imports,
        cold_unit,
    }
}

/// Which nodes the linker has to see, and per module the nodes of other modules it refers to.
/// Whatever another module refers to is seen, and what the outside does.
pub(crate) fn reach_of_symbols(
    program: &Program,
    graph: &Graph,
    owner: &[u32],
    units: usize,
) -> (Vec<bool>, Vec<Vec<bool>>) {
    let nf = program.funcs.len();
    let nodes = owner.len();
    let mut shared = vec![false; nodes];

    for (i, func) in program.funcs.iter().enumerate() {
        if let Some(func) = func
            && matches!(func.linkage, Linkage::Export(_))
        {
            shared[i] = true;
        }
    }

    if let Some(id) = program.check_failed {
        shared[id.0 as usize] = true;
    }

    for (j, g) in program.globals.iter().enumerate() {
        if g.export.is_some() {
            shared[nf + j] = true;
        }
    }

    let mut need: Vec<Vec<bool>> = vec![vec![false; nodes]; units];

    for n in (0..nodes).filter(|&n| graph.live[n]) {
        let k = owner[n] as usize;

        for &r in &graph.refs[n] {
            if owner[r as usize] as usize != k {
                shared[r as usize] = true;
                need[k][r as usize] = true;
            }
        }
    }

    (shared, need)
}

/// The program function each foreign symbol resolves to, if any. A foreign symbol named like a
/// program export is that function (`Backend::declare_foreign`).
fn foreign_exports(program: &Program) -> Vec<Option<u32>> {
    let mut exports: HashMap<&str, u32> = HashMap::default();

    for (i, func) in program.funcs.iter().enumerate() {
        if let Some(func) = func
            && let Linkage::Export(name) = &func.linkage
        {
            exports.entry(name.as_str()).or_insert(i as u32);
        }
    }

    program
        .foreigns
        .iter()
        .map(|f| {
            if f.is_data {
                None
            } else {
                exports.get(f.symbol.as_str()).copied()
            }
        })
        .collect()
}

/// The weight of each node, and the nodes each one refers to.
fn reference_graph(program: &Program, foreign_func: &[Option<u32>]) -> (Vec<usize>, Vec<Vec<u32>>) {
    let nf = program.funcs.len();
    let nodes = nf + program.globals.len();
    let mut weight = vec![0usize; nodes];
    let mut refs: Vec<Vec<u32>> = vec![Vec::new(); nodes];
    let mut scratch = Vec::new();

    for (i, func) in program.funcs.iter().enumerate() {
        if let Some(func) = func {
            weight[i] = func_weight(func);
            references(func, nf, foreign_func, &mut scratch);
            refs[i].clone_from(&scratch);
        }
    }

    for (j, g) in program.globals.iter().enumerate() {
        weight[nf + j] = g.init.len() / 4096 + g.relocs.len() / 8 + 1;
        let mut out: Vec<u32> = g
            .relocs
            .iter()
            .filter_map(|r| match r.target {
                RelocTarget::Global(id) => Some((nf + id.0 as usize) as u32),
                RelocTarget::Func(id) => Some(id.0),
                RelocTarget::Foreign(id) => foreign_func[id.0 as usize],
            })
            .collect();

        out.sort_unstable();
        out.dedup();
        refs[nf + j] = out;
    }

    // Private copies are no one's business but the module that makes them.
    let copy: Vec<bool> = program.globals.iter().map(replicated).collect();

    for targets in &mut refs {
        targets.retain(|&t| (t as usize) < nf || !copy[t as usize - nf]);
    }

    for (j, &is_copy) in copy.iter().enumerate() {
        if is_copy {
            weight[nf + j] = 0;
        }
    }

    (weight, refs)
}

/// A node with one referrer hangs under it. Following those links gives a forest (plus cycles
/// of nodes nothing else refers to, which the walk starts at an arbitrary member). Returns the
/// nodes parents-first, and each node's parent.
fn referrer_forest(refs: &[Vec<u32>], by_rank: &[u32], rank: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let nodes = refs.len();

    // Who refers to each node: none, one node, or several.
    const MANY: u32 = u32::MAX - 1;
    let mut sole = vec![NONE; nodes];

    for (n, targets) in refs.iter().enumerate() {
        for &t in targets {
            if t as usize == n {
                continue;
            }

            let slot = &mut sole[t as usize];

            *slot = if *slot == NONE || *slot == n as u32 {
                n as u32
            } else {
                MANY
            };
        }
    }

    let mut children: Vec<Vec<u32>> = vec![Vec::new(); nodes];
    let mut roots: Vec<u32> = Vec::new();

    for (n, &referrer) in sole.iter().enumerate() {
        match referrer {
            NONE | MANY => roots.push(n as u32),
            parent => children[parent as usize].push(n as u32),
        }
    }

    // The walk goes in canonical order, so the groups it cuts do not depend on how the
    // functions and globals were numbered.
    roots.sort_by_key(|&n| rank[n as usize]);

    for list in &mut children {
        list.sort_by_key(|&n| rank[n as usize]);
    }

    let mut parent = vec![NONE; nodes];
    let mut order: Vec<u32> = Vec::with_capacity(nodes);
    let mut seen = vec![false; nodes];
    let visit = |root: u32, order: &mut Vec<u32>, seen: &mut Vec<bool>, parent: &mut Vec<u32>| {
        let mut stack = vec![root];

        seen[root as usize] = true;

        while let Some(n) = stack.pop() {
            order.push(n);

            for &c in &children[n as usize] {
                if !seen[c as usize] {
                    seen[c as usize] = true;
                    parent[c as usize] = n;
                    stack.push(c);
                }
            }
        }
    };

    for &r in &roots {
        visit(r, &mut order, &mut seen, &mut parent);
    }

    for &n in by_rank {
        if !seen[n as usize] {
            visit(n, &mut order, &mut seen, &mut parent);
        }
    }

    (order, parent)
}

/// The nodes (functions, then globals) in an order that does not depend on how they were
/// numbered: by their symbolic key (`Program::func_keys`, `Program::global_keys`).
pub(crate) fn canonical_order(program: &Program) -> Vec<u32> {
    let nf = program.funcs.len();
    let key = |n: u32| -> (bool, u64) {
        let n = n as usize;

        if n < nf {
            (false, program.func_keys.get(n).copied().unwrap_or(0))
        } else {
            (true, program.global_keys.get(n - nf).copied().unwrap_or(0))
        }
    };
    let mut nodes: Vec<u32> = (0..(nf + program.globals.len()) as u32).collect();

    nodes.sort_by_key(|&n| (key(n), n));
    nodes
}

/// Cut subtrees where a group would outgrow its share. Returns each node's group and each
/// group's weight.
fn cut_groups(
    order: &[u32],
    parent: &[u32],
    weight: &[usize],
    units: usize,
) -> (Vec<u32>, Vec<usize>) {
    let nodes = order.len();
    let total: usize = weight.iter().sum();
    let cap = (total / (units * 2)).max(1);
    let mut acc = weight.to_vec();
    let mut group_root = vec![false; nodes];
    let mut kids: Vec<Vec<u32>> = vec![Vec::new(); nodes];

    for &n in order {
        let p = parent[n as usize];

        if p != NONE {
            kids[p as usize].push(n);
        }
    }

    for &n in order.iter().rev() {
        let mut list = std::mem::take(&mut kids[n as usize]);

        list.sort_by_key(|&k| std::cmp::Reverse(acc[k as usize]));
        let mut sum = weight[n as usize] + list.iter().map(|&k| acc[k as usize]).sum::<usize>();

        for &k in &list {
            if sum <= cap {
                break;
            }

            group_root[k as usize] = true;
            sum -= acc[k as usize];
        }

        acc[n as usize] = sum;

        if parent[n as usize] == NONE {
            group_root[n as usize] = true;
        }
    }

    let mut group = vec![0u32; nodes];
    let mut group_weight: Vec<usize> = Vec::new();

    for &n in order {
        let p = parent[n as usize];

        group[n as usize] = if group_root[n as usize] || p == NONE {
            group_weight.push(acc[n as usize]);
            (group_weight.len() - 1) as u32
        } else {
            group[p as usize]
        };
    }

    (group, group_weight)
}

/// Whether a module that reads the global of another holds a copy of it. Constant data folds into
/// the code that reads it; a zero default value turns a copy into a memset (`replicated`).
pub(crate) fn is_constant_data(g: &jaic::ir::Global) -> bool {
    g.read_only && g.export.is_none() && g.size <= GLOBAL_IMPORT_MAX && !replicated(g)
}

/// Small functions another module calls are copied into the caller's module. Returns the nodes
/// each module takes; marks what the copies in turn make shared or needed.
fn choose_imports(
    program: &Program,
    (weight, refs, rank): (&[usize], &[Vec<u32>], &[u32]),
    owner: &[u32],
    shared: &mut [bool],
    need: &mut [Vec<bool>],
    (cold_unit, cold): (Option<u32>, &[bool]),
) -> Vec<Vec<u32>> {
    let nf = program.funcs.len();
    let nodes = owner.len();
    let units = need.len();
    // A function declared `inline` has to be inlined at every call, which a call into another
    // module cannot be: it is copied into each module that calls it, outside the budget.
    let always_inline = |n: usize| -> bool {
        n < nf
            && program.funcs[n]
                .as_ref()
                .is_some_and(|f| f.inline == jaic::ir::InlineHint::Always)
    };
    let importable = |n: usize| -> bool {
        // Cold code is never inlined: its callers keep calling the unoptimized module.
        if cold[n] {
            return false;
        }

        if n >= nf {
            return is_constant_data(&program.globals[n - nf]);
        }

        program.funcs[n]
            .as_ref()
            .is_some_and(|f| !matches!(f.linkage, Linkage::Export(_)))
            && (weight[n] <= IMPORT_MAX || always_inline(n))
    };
    let mut owned_weight = vec![0usize; units];

    for n in (0..nodes).filter(|&n| owner[n] != NONE) {
        owned_weight[owner[n] as usize] += weight[n];
    }

    let mut imports: Vec<Vec<u32>> = vec![Vec::new(); units];
    // Per module, how many nodes (its own or imported) refer to each node, to import the
    // functions with the most callers per instruction first.
    let mut callers = vec![0u32; nodes];

    for k in 0..units {
        // The cold module is not optimized, so a copy would only be lowered and thrown away.
        if cold_unit == Some(k as u32) {
            continue;
        }

        let budget = owned_weight[k] * IMPORT_BUDGET_PERCENT / 100;
        let mut used = 0usize;

        callers.fill(0);

        for n in 0..nodes {
            if owner[n] as usize == k {
                for &r in &refs[n] {
                    callers[r as usize] += 1;
                }
            }
        }

        let priority = |n: usize, callers: &[u32]| -> u64 {
            u64::from(callers[n]) * 4096 / (weight[n] as u64 + 8)
        };
        // Equal priorities go to the node that comes first in the canonical order, not to the one
        // that was numbered first.
        let mut queue: std::collections::BinaryHeap<(u64, std::cmp::Reverse<u32>, u32)> = (0
            ..nodes as u32)
            .filter(|&n| need[k][n as usize] && importable(n as usize))
            .map(|n| {
                (
                    priority(n as usize, &callers),
                    std::cmp::Reverse(rank[n as usize]),
                    n,
                )
            })
            .collect();
        let mut imported = vec![false; nodes];

        while let Some((_, _, n)) = queue.pop() {
            let n = n as usize;

            if imported[n] || (n < nf && !always_inline(n) && used + weight[n] > budget) {
                continue;
            }

            imported[n] = true;

            if n < nf && !always_inline(n) {
                used += weight[n];
            }

            imports[k].push(n as u32);

            for &r in &refs[n] {
                let r = r as usize;

                if owner[r] as usize != k {
                    shared[r] = true;

                    if !need[k][r] {
                        need[k][r] = true;
                    }

                    callers[r] += 1;

                    if importable(r) && !imported[r] {
                        queue.push((priority(r, &callers), std::cmp::Reverse(rank[r]), r as u32));
                    }
                }
            }
        }

        imports[k].sort_unstable();
    }

    imports
}

/// Instructions a function may reach once the optimizer has inlined what it will inline into it.
pub(crate) const INLINE_CAP: usize = 4_000;

/// IR instructions in a function up to which the inliner takes it at every call site.
const INLINE_SMALL: usize = 50;

/// The functions to keep out of their callers (`noinline`) so that no function grows past
/// `cap` instructions by inlining.
///
/// The inliner takes a function with a single caller whatever its size, bottom up, so a function
/// that calls many drivers ends up holding all of their trees: a procedure that is `main` or an
/// `init` of a large program becomes tens of thousands of instructions, and the loop passes
/// (`LoopFullUnroll`, `LoopUnroll`, `LoopVectorize`, `IndVarSimplify`) cost more than linear in
/// the size of the function they run on. This estimates what the inliner will produce (a callee
/// counts at each call site when it has one caller or is small) and, bottom up, cuts the largest
/// callees of a function that would outgrow the cap.
pub(crate) fn inline_cuts(program: &Program, cap: usize) -> Vec<bool> {
    let nf = program.funcs.len();
    let weight: Vec<usize> = program
        .funcs
        .iter()
        .map(|f| f.as_ref().map_or(0, func_weight))
        .collect();
    let mut sites: Vec<Vec<u32>> = vec![Vec::new(); nf];
    let mut calls = vec![0u32; nf];

    for (i, func) in program.funcs.iter().enumerate() {
        let Some(func) = func else {
            continue;
        };

        for block in &func.blocks {
            for inst in &block.insts {
                if let Inst::Call(call) = inst
                    && let Callee::Func(id) = &call.callee
                {
                    let g = id.0 as usize;

                    if g != i {
                        sites[i].push(id.0);
                        calls[g] += 1;
                    }
                }
            }
        }
    }

    let inlinable = |g: usize| -> bool {
        let Some(func) = &program.funcs[g] else {
            return false;
        };

        if func.linkage != Linkage::Internal || func.inline == jaic::ir::InlineHint::Never {
            return false;
        }

        // A non-call reference (including runtime metadata) does not prevent
        // LLVM from inlining a direct call. Conservatively account for a sole
        // direct caller even when a function's address also escapes. Ignoring
        // that edge can hide an arbitrarily large inline expansion from the cap.
        func.inline == jaic::ir::InlineHint::Always || weight[g] <= INLINE_SMALL || calls[g] == 1
    };
    let cuttable = |g: usize| {
        program.funcs[g]
            .as_ref()
            .is_some_and(|f| f.inline == jaic::ir::InlineHint::Default)
    };

    // Callees before callers; a call back to a function still being visited is a cycle and is
    // taken as not inlined.
    let mut state = vec![0u8; nf]; // 0 new, 1 visiting, 2 done
    let mut estimate = vec![0usize; nf];
    let mut cut = vec![false; nf];

    // Visiting and breaking ties follow the functions' keys, not their numbers: where a cycle is
    // entered decides which call in it counts as not inlined.
    let key = |g: usize| program.func_keys.get(g).copied().unwrap_or(0);
    let mut roots: Vec<usize> = (0..nf).collect();

    roots.sort_by_key(|&g| (key(g), g));

    for root in roots {
        if state[root] != 0 {
            continue;
        }

        let mut stack: Vec<(u32, usize)> = vec![(root as u32, 0)];

        state[root] = 1;

        while let Some(&(f, next)) = stack.last() {
            let f = f as usize;

            if let Some(&g) = sites[f].get(next) {
                if let Some(top) = stack.last_mut() {
                    top.1 += 1;
                }

                if state[g as usize] == 0 {
                    state[g as usize] = 1;
                    stack.push((g, 0));
                }

                continue;
            }

            stack.pop();
            state[f] = 2;
            // What each inlinable callee adds, summed over its call sites.
            let mut parts: Vec<(usize, u32)> = Vec::new(); // (total, callee)
            let mut seen: HashMap<u32, usize> = HashMap::default();

            for &g in &sites[f] {
                if state[g as usize] == 2 && inlinable(g as usize) && !cut[g as usize] {
                    *seen.entry(g).or_insert(0) += estimate[g as usize];
                }
            }

            parts.extend(seen.into_iter().map(|(g, total)| (total, g)));
            let mut sum = weight[f] + parts.iter().map(|p| p.0).sum::<usize>();

            if sum > cap {
                parts.sort_unstable_by_key(|&(total, g)| {
                    (std::cmp::Reverse(total), key(g as usize), g)
                });

                for &(total, g) in &parts {
                    if sum <= cap {
                        break;
                    }

                    if cuttable(g as usize) {
                        cut[g as usize] = true;
                        sum -= total;
                    }
                }
            }

            estimate[f] = sum;
        }
    }

    cut
}

#[cfg(test)]
mod tests {
    use jaic::ir::{Builder, Callee, Conv, FuncId, Linkage, Sig};

    use super::*;

    const FUNCS: usize = 24;

    /// A program of functions of equal size that call each other, made with its functions
    /// numbered in `order` (the function `order[0]` gets number 0). Every function keeps its key.
    fn program(order: &[usize]) -> (Program, Vec<FuncId>) {
        let mut program = Program::default();
        let mut ids = vec![FuncId(0); FUNCS];

        for &i in order {
            let key = (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);

            ids[i] = program.reserve_func(format!("f{i}"), key);
        }

        for i in 0..FUNCS {
            let sig = Sig {
                params: Vec::new(),
                returns: Vec::new(),
                conv: Conv::Jai,
                c_varargs: false,
                c_fixed: 0,
                c_abi: None,
            };
            let mut b = Builder::new(format!("f{i}"), sig);

            for callee in [(i * 7 + 1) % FUNCS, (i * 5 + 3) % FUNCS] {
                if callee != i {
                    b.call(Callee::Func(ids[callee]), Vec::new(), &[]);
                }
            }

            b.ret(Vec::new());
            let mut func = b.finish();

            if i == 0 {
                func.linkage = Linkage::Export("main".into());
            }

            program.funcs[ids[i].0 as usize] = Some(func);
        }

        (program, ids)
    }

    /// What the plan decides for each function, by the function's number in the source.
    fn decisions(order: &[usize]) -> Vec<(u32, bool, Vec<u32>)> {
        let (program, ids) = program(order);
        let plan = plan(&program, &Graph::new(&program, false), 3);

        (0..FUNCS)
            .map(|i| {
                let id = ids[i].0 as usize;
                let imported_by: Vec<u32> = (0..plan.imports.len() as u32)
                    .filter(|&k| plan.imports[k as usize].contains(&(id as u32)))
                    .collect();

                (plan.func_owner[id], plan.func_shared[id], imported_by)
            })
            .collect()
    }

    /// The division of an optimizing build among modules follows the functions' keys, so it is
    /// the same whichever order the functions were numbered in.
    #[test]
    fn the_partition_does_not_follow_function_numbers() {
        let forward: Vec<usize> = (0..FUNCS).collect();
        let backward: Vec<usize> = (0..FUNCS).rev().collect();
        let shuffled: Vec<usize> = (0..FUNCS).map(|i| (i * 11 + 5) % FUNCS).collect();
        let base = decisions(&forward);

        assert_eq!(decisions(&backward), base, "numbered backward");
        assert_eq!(decisions(&shuffled), base, "numbered in another order");
    }
}
