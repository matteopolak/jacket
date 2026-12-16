//! Which modules a module cache could not serve, and why
//! ([module cache](../../../../docs/compiler/module-cache.md#detection)).
//!
//! Nothing is cached yet. While a program compiles, the places that see something a cached
//! module could not replay mark the module they happened for with a [`Reason`], and
//! [`Compiler::cache_report`] lists every imported module as cached or rerun with its reasons.
use std::collections::BTreeMap;
use std::path::PathBuf;

use super::{Compiler, ModuleId};
use crate::interp::unit_events::UnitEvent;
use crate::sema::options_access::Observed;
use crate::source::{FileId, Span};

/// Why a module is always rerun instead of served from a cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// Compile-time code made a foreign call outside the pure allow-list.
    HostCall,
    /// Compile-time code called a `Compiler` operation that changes state or waits.
    CompilerApi,
    /// A syntax tree or type was handed to compile-time code.
    CodeExport,
    /// The module writes names into another module (`#poke_name`).
    ForeignWrite,
    /// The module has a value that cannot be written to an artifact.
    Unserializable,
    /// A `#run` in the module trapped, or the module failed to load.
    RunTrap,
    /// The module is part of an `#import` cycle.
    Cycle,
    /// In a cross build, a plain `#run` could not leave the target compiler for the host twin.
    HostTwin,
}

impl Reason {
    /// The code the design names it by.
    pub fn code(self) -> &'static str {
        match self {
            Reason::HostCall => "host-call",
            Reason::CompilerApi => "compiler-api",
            Reason::CodeExport => "code-export",
            Reason::ForeignWrite => "foreign-write",
            Reason::Unserializable => "unserializable",
            Reason::RunTrap => "run-trap",
            Reason::Cycle => "cycle",
            Reason::HostTwin => "host-twin",
        }
    }
}

/// The reasons each module has been marked with so far, by module.
#[derive(Default)]
pub struct CacheLedger {
    marks: BTreeMap<u32, Vec<(Reason, String)>>,
    /// The options each module's procedures and runs have read.
    options: BTreeMap<u32, Observed>,
}

impl CacheLedger {
    /// Marks `module`. The same reason with the same detail is kept once.
    pub fn mark(&mut self, module: ModuleId, reason: Reason, detail: String) {
        let marks = self.marks.entry(module.0).or_default();

        if !marks.iter().any(|(r, d)| *r == reason && *d == detail) {
            marks.push((reason, detail));
        }
    }

    /// Adds `read` to the options `module` has been seen to depend on.
    pub fn observe(&mut self, module: ModuleId, read: Observed) {
        let seen = self.options.entry(module.0).or_default();

        *seen = seen.union(read);
    }

    /// The options read by `module`'s procedures and runs so far.
    pub fn options_of(&self, module: ModuleId) -> Observed {
        self.options.get(&module.0).copied().unwrap_or_default()
    }

    fn of(&self, module: ModuleId) -> &[(Reason, String)] {
        self.marks.get(&module.0).map_or(&[], Vec::as_slice)
    }
}

/// One imported module and the reasons it would be rerun (none: it would be cached).
pub struct UnitReport {
    pub name: String,
    pub path: Option<PathBuf>,
    pub reasons: Vec<(Reason, String)>,
    /// The build options the module's code read.
    pub options: Observed,
}

impl UnitReport {
    /// `cached Name (path)` or `rerun code (detail) Name (path)`, one line per reason.
    pub fn lines(&self) -> Vec<String> {
        let place = self
            .path
            .as_ref()
            .map_or_else(String::new, |p| format!(" ({})", p.display()));

        if self.reasons.is_empty() {
            return vec![format!("cached {}{place}", self.name)];
        }

        self.reasons
            .iter()
            .map(|(reason, detail)| {
                let detail = if detail.is_empty() {
                    String::new()
                } else {
                    format!(" ({detail})")
                };

                format!("rerun {}{detail} {}{place}", reason.code(), self.name)
            })
            .collect()
    }
}

impl UnitReport {
    /// `reads Name option, option`: the build options the module's code read, if any.
    pub fn options_line(&self) -> Option<String> {
        let names = self.options.names();

        (!names.is_empty()).then(|| format!("reads {} {}", self.name, names.join(", ")))
    }
}

impl Compiler {
    fn module_of_file(&self, file: FileId) -> Option<ModuleId> {
        self.src
            .files
            .iter()
            .find(|f| f.id == file)
            .map(|f| f.module)
    }

    /// Adds the options read while checking something written at `span` to its module.
    pub(in crate::sema) fn note_options_read(&mut self, span: Span, read: Observed) {
        if read != Observed::default()
            && let Some(module) = self.module_of_file(span.file)
        {
            self.meta.cache.observe(module, read);
        }
    }

    /// Marks the module `span` is written in, if it is in one.
    pub(in crate::sema) fn note_unit(&mut self, span: Span, reason: Reason, detail: String) {
        if let Some(module) = self.module_of_file(span.file) {
            self.meta.cache.mark(module, reason, detail);
        }
    }

    /// Attributes what the run that has just finished at `span` did to the module it is written
    /// in. `trapped`: it ended in an error.
    pub(in crate::sema) fn note_run_events(&mut self, span: Span, trapped: bool) {
        let events = self.ct.interp.unit_events.drain();

        for event in events {
            let (reason, detail) = match event {
                UnitEvent::HostCall(id) => (
                    Reason::HostCall,
                    self.out.program.foreigns[id.0 as usize].symbol.clone(),
                ),
                UnitEvent::CompilerApi(name) => (Reason::CompilerApi, name.to_string()),
                UnitEvent::CodeExport => (Reason::CodeExport, String::new()),
            };

            self.note_unit(span, reason, detail);
        }

        if trapped {
            self.note_unit(span, Reason::RunTrap, "a #run failed".into());
        }
    }

    /// The modules `module` imports, from the imports of its own scope and of its files.
    fn imported_modules(&self, module: ModuleId) -> Vec<ModuleId> {
        let mut scopes = vec![self.ns.modules[module.0 as usize].scope];

        scopes.extend(
            self.src
                .files
                .iter()
                .filter(|f| f.module == module)
                .map(|f| f.scope),
        );

        let mut out: Vec<ModuleId> = scopes
            .iter()
            .flat_map(|s| self.ns.scopes[s.0 as usize].imports.iter())
            .filter_map(|import| import.module)
            .filter(|&m| m != module)
            .collect();

        out.sort_unstable();
        out.dedup();
        out
    }

    /// The modules that take part in an `#import` cycle (strongly connected sets of more than
    /// one module).
    fn cyclic_modules(&self) -> Vec<ModuleId> {
        let n = self.ns.modules.len();
        let edges: Vec<Vec<usize>> = (0..n)
            .map(|m| {
                self.imported_modules(ModuleId(m as u32))
                    .into_iter()
                    .map(|i| i.0 as usize)
                    .collect()
            })
            .collect();
        // Iterative Tarjan.
        let (mut index, mut low) = (vec![usize::MAX; n], vec![0; n]);
        let (mut on_stack, mut stack, mut next) = (vec![false; n], Vec::new(), 0);
        let mut cyclic = Vec::new();

        for root in 0..n {
            if index[root] != usize::MAX {
                continue;
            }

            let mut work = vec![(root, 0usize)];

            while let Some(&mut (v, ref mut at)) = work.last_mut() {
                if *at == 0 {
                    index[v] = next;
                    low[v] = next;
                    next += 1;
                    stack.push(v);
                    on_stack[v] = true;
                }

                if let Some(&w) = edges[v].get(*at) {
                    *at += 1;

                    if index[w] == usize::MAX {
                        work.push((w, 0));
                    } else if on_stack[w] {
                        low[v] = low[v].min(index[w]);
                    }

                    continue;
                }

                work.pop();

                if let Some(&(parent, _)) = work.last() {
                    low[parent] = low[parent].min(low[v]);
                }

                if low[v] == index[v] {
                    let mut set = Vec::new();

                    while let Some(w) = stack.pop() {
                        on_stack[w] = false;
                        set.push(w);

                        if w == v {
                            break;
                        }
                    }

                    if set.len() > 1 {
                        cyclic.extend(set.into_iter().map(|m| ModuleId(m as u32)));
                    }
                }
            }
        }

        cyclic
    }

    /// Every imported module (not the program's own) as cached or rerun, with the reasons.
    /// `-cache_stats` prints it. Nothing is cached yet: this says what would be.
    pub fn cache_report(&mut self) -> Vec<UnitReport> {
        for module in self.cyclic_modules() {
            self.meta.cache.mark(module, Reason::Cycle, String::new());
        }

        for (_, name, scope) in self.ns.pokes.iter().map(|(a, b, c)| (a, b, c)) {
            let module = self.ns.scopes[scope.0 as usize].module;

            self.meta
                .cache
                .mark(module, Reason::ForeignWrite, format!("#poke_name {name}"));
        }

        let failed: Vec<ModuleId> = self.ns.module_failures.keys().copied().collect();

        for module in failed {
            self.meta
                .cache
                .mark(module, Reason::RunTrap, "the module failed to load".into());
        }

        (0..self.ns.modules.len())
            .map(|m| ModuleId(m as u32))
            .filter(|&m| Some(m) != self.ns.main_module)
            .filter_map(|m| {
                let module = &self.ns.modules[m.0 as usize];

                module.path.as_ref()?;

                Some(UnitReport {
                    name: module.name.clone(),
                    path: module.path.clone(),
                    reasons: self.meta.cache.of(m).to_vec(),
                    options: self.meta.cache.options_of(m),
                })
            })
            .collect()
    }
}
