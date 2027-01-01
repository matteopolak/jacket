//! The symbols of an object, as every writer keeps them: ids in the order declared, each with its
//! binding, kind and name, and where it is defined. Which of them a symbol table holds is a rule
//! here too ([`Symbols::table`]). How a format encodes an entry is its writer's.

use crate::{Binding, ObjectError, SectionId, SymId, SymKind, SymbolNames};

/// Where a symbol is defined.
#[derive(Clone, Copy)]
pub(crate) struct Def {
    pub(crate) sec: u32,
    pub(crate) off: u64,
    pub(crate) size: u64,
}

const UNDEFINED: u32 = u32::MAX;

enum Names<'a> {
    One {
        start: u32,
        len: u32,
    },
    Run(SymbolNames<'a>),
}

/// Symbols with consecutive ids declared together: one named symbol, or a run of local ones.
pub(crate) struct Run<'a> {
    pub(crate) base: u32,
    pub(crate) count: u32,
    pub(crate) kind: SymKind,
    pub(crate) binding: Binding,
    names: Names<'a>,
}

/// A set of symbol ids.
#[derive(Clone, Debug)]
pub(crate) struct SymSet(Vec<u64>);

impl SymSet {
    /// An empty set for ids below `len`.
    pub(crate) fn below(len: u32) -> Self {
        Self(vec![0; (len as usize).div_ceil(64)])
    }

    pub(crate) fn insert(&mut self, id: u32) {
        self.0[id as usize / 64] |= 1 << (id % 64);
    }

    #[inline]
    pub(crate) fn contains(&self, id: u32) -> bool {
        self.0
            .get(id as usize / 64)
            .is_some_and(|word| word >> (id % 64) & 1 == 1)
    }
}

#[derive(Default)]
pub(crate) struct Symbols<'a> {
    /// The names of the symbols declared one at a time, end to end.
    names: String,
    runs: Vec<Run<'a>>,
    len: u32,
    /// By id; ids past the end are undefined.
    defs: Vec<Def>,
}

impl<'a> Symbols<'a> {
    /// The number of symbols declared.
    pub(crate) fn len(&self) -> u32 {
        self.len
    }

    /// Declares one symbol.
    pub(crate) fn add(&mut self, name: &str, binding: Binding, kind: SymKind) -> SymId {
        let start = self.names.len() as u32;

        self.names.push_str(name);
        self.push(
            1,
            binding,
            kind,
            Names::One {
                start,
                len: name.len() as u32,
            },
        )
    }

    /// Declares `count` local symbols whose names `name` writes when they are asked for.
    pub(crate) fn add_locals(&mut self, count: u32, kind: SymKind, name: SymbolNames<'a>) -> SymId {
        self.push(count, Binding::Local, kind, Names::Run(name))
    }

    fn push(&mut self, count: u32, binding: Binding, kind: SymKind, names: Names<'a>) -> SymId {
        let base = self.len;

        self.len += count;
        self.runs.push(Run {
            base,
            count,
            kind,
            binding,
            names,
        });
        SymId(base)
    }

    pub(crate) fn define(&mut self, sym: SymId, section: SectionId, off: u64, size: u64) {
        debug_assert!(sym.0 < self.len);

        let at = sym.0 as usize;

        if self.defs.len() <= at {
            self.defs.resize(
                at + 1,
                Def {
                    sec: UNDEFINED,
                    off: 0,
                    size: 0,
                },
            );
        }

        self.defs[at] = Def {
            sec: section.0,
            off,
            size,
        };
    }

    #[inline]
    pub(crate) fn def(&self, id: u32) -> Option<Def> {
        self.defs
            .get(id as usize)
            .copied()
            .filter(|d| d.sec != UNDEFINED)
    }

    /// Every definition, by id.
    pub(crate) fn defs(&self) -> impl Iterator<Item = (u32, Def)> {
        (0..)
            .zip(&self.defs)
            .filter(|(_, d)| d.sec != UNDEFINED)
            .map(|(id, d)| (id, *d))
    }

    /// The runs, in id order.
    pub(crate) fn runs(&self) -> &[Run<'a>] {
        &self.runs
    }

    #[inline]
    pub(crate) fn run_of(&self, id: u32) -> &Run<'a> {
        &self.runs[self.runs.partition_point(|r| r.base <= id) - 1]
    }

    /// [`run_of`](Self::run_of) for ids asked in ascending order, which steps on from the last
    /// run instead of searching; an id below it starts over.
    #[inline]
    pub(crate) fn cursor<'s>(&'s self) -> impl FnMut(u32) -> &'s Run<'a> {
        let mut run = 0;

        move |id| {
            if self.runs[run].base > id {
                run = 0;
            }

            while run + 1 < self.runs.len() && self.runs[run + 1].base <= id {
                run += 1;
            }

            &self.runs[run]
        }
    }

    /// The name of a symbol declared on its own.
    #[inline]
    pub(crate) fn single_name(&self, run: &Run<'a>) -> Option<&str> {
        match run.names {
            Names::One {
                start,
                len,
            } => Some(&self.names[start as usize..(start + len) as usize]),
            Names::Run(_) => None,
        }
    }

    /// Appends the name of `id`, which is in `run`.
    #[inline]
    pub(crate) fn name_in(&self, run: &Run<'a>, id: u32, out: &mut String) {
        match run.names {
            Names::One {
                start,
                len,
            } => out.push_str(&self.names[start as usize..(start + len) as usize]),
            Names::Run(ref write) => write(id - run.base, out),
        }
    }

    /// Appends the name of `id`.
    pub(crate) fn name_into(&self, id: u32, out: &mut String) {
        self.name_in(self.run_of(id), id, out);
    }

    pub(crate) fn name_of(&self, id: u32) -> String {
        let mut name = String::new();

        self.name_into(id, &mut name);
        name
    }

    /// Where `sym` is defined, as [`ObjectSink::defined_at`](crate::ObjectSink::defined_at) says.
    pub(crate) fn defined_at(&self, sym: SymId) -> Option<(SectionId, u64)> {
        self.def(sym.0).map(|d| (SectionId(d.sec), d.off))
    }

    /// The symbols a table holds, locals then globals, each in id order: every defined local, and
    /// every other symbol that is defined or `referenced` by a relocation the file keeps.
    ///
    /// # Errors
    /// A local that is referenced and not defined.
    #[inline]
    pub(crate) fn table(&self, referenced: &SymSet) -> Result<[Vec<u32>; 2], ObjectError> {
        let mut table: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
        let mut run_of = self.cursor();

        for id in 0..self.len {
            let defined = self.def(id).is_some();
            let used = referenced.contains(id);

            match run_of(id).binding {
                Binding::Local if defined => table[0].push(id),
                Binding::Local if used => return Err(ObjectError::Undefined(self.name_of(id))),
                Binding::Local => {}
                _ if defined || used => table[1].push(id),
                _ => {}
            }
        }

        Ok(table)
    }
}
