//! What a stopped program shows of its frames: locals, their values, and path expressions.
//!
//! Variables come from the procedure's `FuncDebug` (`ir::DebugVar`), found in memory through
//! the slot their address names and the frame base the debug form recorded at each
//! `Op::Line` (`DebugState::bases`). Reads go through `Interp::read`, which refuses an address
//! the program made up instead of faulting.
use super::Interp;
use super::debug::Handle;
use super::expression::{self, Value};
use super::inspect::{self, Child, Memory, Place, ProgramTypes, Scalar, Types};
use crate::debugger::{ScopeInfo, VariableInfo};
use crate::ir::{FuncId, Inst, Program};

/// Reads program memory through an interpreter's checked reads.
struct Reader<'a>(&'a Interp);

impl Memory for Reader<'_> {
    fn read(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        self.0.read(addr, len)
    }
}

/// The variables of each place a procedure has statements at, as indexes of its debug variables.
type Seen = std::collections::BTreeMap<(u32, u32, u32), std::sync::Arc<[usize]>>;

/// What a procedure's code says about where its variables are, found once: a condition on a hot
/// line asks at every hit.
#[derive(Default)]
pub(super) struct FuncLayout {
    /// `Inst::Loc` markers: file, line, column, scope.
    locs: Vec<(u32, u32, u32, u32)>,
    /// The slot each `SlotAddr` register names.
    slots: Vec<(crate::ir::Val, crate::ir::SlotId)>,
    /// The variables (indexes of `FuncDebug::vars`) a statement at a place sees, innermost scope
    /// first, once its scopes and shadowing are settled.
    seen: std::sync::Mutex<Seen>,
}

impl FuncLayout {
    /// The variables a statement at `loc` sees, as indexes of `debug.vars` in the order the
    /// Variables view lists them: parameters first, then locals by declaration. A name in an
    /// inner scope hides an outer one. Found once per place.
    fn shown_at(
        &self,
        debug: &crate::ir::FuncDebug,
        loc: (u32, u32, u32),
    ) -> std::sync::Arc<[usize]> {
        let mut memo = self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if let Some(known) = memo.get(&loc) {
            return std::sync::Arc::clone(known);
        }

        let scope = self
            .locs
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
                let declared = v.arg > 0 || (v.line, v.col) <= (loc.1, loc.2);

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

        let shown: std::sync::Arc<[usize]> = shown.into();

        memo.insert(loc, std::sync::Arc::clone(&shown));
        shown
    }
}

impl Interp {
    /// The layout of procedure `id`, from the cache `debug_built` empties.
    fn layout_of(&self, id: FuncId, func: &crate::ir::Func) -> std::sync::Arc<FuncLayout> {
        let Some(state) = self.debug.as_ref() else {
            return std::sync::Arc::default();
        };
        let mut layouts = state.layouts.borrow_mut();
        let at = id.0 as usize;

        if layouts.len() <= at {
            layouts.resize(at + 1, None);
        }

        std::sync::Arc::clone(layouts[at].get_or_insert_with(|| {
            let mut layout = FuncLayout::default();

            for inst in func.blocks.iter().flat_map(|b| &b.insts) {
                match *inst {
                    Inst::Loc {
                        file,
                        line,
                        col,
                        scope,
                    } => layout.locs.push((file, line, col, scope)),
                    Inst::SlotAddr {
                        dst,
                        slot,
                    } => layout.slots.push((dst, slot)),
                    _ => {}
                }
            }

            std::sync::Arc::new(layout)
        }))
    }

    /// The current location of frame `i` (an index of `calls`).
    fn frame_loc(&self, i: usize) -> Option<(u32, u32, u32)> {
        if i + 1 == self.calls.len() {
            self.loc
        } else {
            self.calls.get(i + 1).and_then(|c| c.1)
        }
    }

    /// The variables visible at frame `i`'s statement, parameters first, each with where it
    /// lives. A name declared in an inner scope hides an outer one.
    pub(super) fn frame_locals(&self, program: &Program, i: usize) -> Vec<(String, Place)> {
        self.locals_named(program, i, None)
    }

    /// Where the variable `name` of frame `i` is, if the frame sees one.
    fn frame_local(&self, program: &Program, i: usize, name: &str) -> Option<Place> {
        self.locals_named(program, i, Some(name))
            .into_iter()
            .next()
            .map(|(_, place)| place)
    }

    /// `frame_locals`, only the variables called `only` when given: a condition that is
    /// asked at every pass of a hot line reads the names it mentions.
    fn locals_named(
        &self,
        program: &Program,
        i: usize,
        only: Option<&str>,
    ) -> Vec<(String, Place)> {
        let Some(&(id, _)) = self.calls.get(i) else {
            return Vec::new();
        };
        let Some(func) = program.funcs.get(id.0 as usize).and_then(Option::as_ref) else {
            return Vec::new();
        };
        let (Some(debug), Some(loc), Some(base)) = (
            func.debug.as_ref(),
            self.frame_loc(i),
            self.debug.as_ref().and_then(|d| d.base_of(i)),
        ) else {
            return Vec::new();
        };
        let layout = self.layout_of(id, func);
        let shown = layout.shown_at(debug, loc);

        shown
            .iter()
            .map(|&at| &debug.vars[at])
            .filter(|v| only.is_none_or(|name| v.name == name))
            .filter_map(|var| {
                self.var_place(program, id, base, var, &layout)
                    .map(|place| (var.name.clone(), place))
            })
            .collect()
    }

    /// Where `var` of procedure `id`, running in the frame at host address `base`, lives.
    fn var_place(
        &self,
        program: &Program,
        id: FuncId,
        base: u64,
        var: &crate::ir::DebugVar,
        layout: &FuncLayout,
    ) -> Option<Place> {
        let func = program.funcs.get(id.0 as usize)?.as_ref()?;
        let frame = self.frames.get(id.0 as usize)?.as_ref()?;
        let ty = u64::from(var.ty);
        let slot = layout
            .slots
            .iter()
            .find_map(|&(reg, slot)| (reg == var.addr).then_some(slot));

        match slot {
            Some(slot) => {
                let off = *frame.offsets.get(slot.0 as usize)?;
                let mut addr = self.program_addr(base + off);

                if var.indirect {
                    addr = self.read_ptr(addr)?;
                }

                Some(Place {
                    addr,
                    ty,
                })
            }
            // An aggregate parameter arrives by pointer, which the register holds.
            None if (var.addr.0 as usize) < func.sig.params.len() => {
                let regs = self.memory().registers(frame.regs(base));

                Some(Place {
                    addr: regs.get(var.addr.0),
                    ty,
                })
            }
            None => None,
        }
    }

    fn types<'a>(
        &self,
        program: &'a Program,
        reader: &'a Reader<'a>,
    ) -> ProgramTypes<'a, Reader<'a>> {
        ProgramTypes {
            debug_types: &program.debug_types,
            memory: reader,
        }
    }

    /// A variable as the Variables view shows it, with a handle when it can be opened.
    fn variable_of(&mut self, program: &Program, name: &str, place: Place) -> VariableInfo {
        let reader = Reader(self);
        let types = self.types(program, &reader);
        let value = inspect::summary(&types, &reader, place);
        let type_name = types.name(place.ty);
        let (count, indexed) = inspect::child_count(&types, &reader, place);

        let reference = if count > 0 {
            self.debug
                .as_mut()
                .map_or(0, |d| d.handle(Handle::Place(place)))
        } else {
            0
        };

        VariableInfo {
            name: name.to_string(),
            value,
            type_name,
            reference,
            indexed: if indexed {
                count
            } else {
                0
            },
            named: if indexed {
                0
            } else {
                count
            },
        }
    }

    pub(super) fn debug_scopes(&mut self, frame: i64) -> Vec<ScopeInfo> {
        // A frame of a run that is waiting (id -1) has no memory to read from here.
        let (Some(state), Ok(frame)) = (self.debug.as_mut(), usize::try_from(frame)) else {
            return Vec::new();
        };

        vec![ScopeInfo {
            name: "Locals".into(),
            reference: state.handle(Handle::Locals(frame)),
        }]
    }

    pub(super) fn debug_variables(
        &mut self,
        program: &Program,
        reference: i64,
        start: u64,
        count: u64,
    ) -> Vec<VariableInfo> {
        match self.debug.as_ref().and_then(|d| d.handle_at(reference)) {
            Some(Handle::Locals(frame)) => {
                let locals = self.frame_locals(program, frame);

                locals
                    .into_iter()
                    .map(|(name, place)| self.variable_of(program, &name, place))
                    .collect()
            }
            Some(Handle::Place(place)) => {
                let kids: Vec<Child> = {
                    let reader = Reader(self);
                    let types = self.types(program, &reader);

                    inspect::children(&types, &reader, place, start, count)
                };

                kids.into_iter()
                    .map(|child| self.variable_of(program, &child.name, child.place))
                    .collect()
            }
            None => Vec::new(),
        }
    }

    /// The value of the path `expression` in frame `frame`.
    pub(super) fn debug_evaluate(
        &mut self,
        program: &Program,
        frame: Option<i64>,
        expression: &str,
    ) -> Result<VariableInfo, String> {
        let frame = match frame {
            None => self.calls.len().saturating_sub(1),
            Some(f) => usize::try_from(f).map_err(|_| {
                "a frame of a run that is waiting has no variables to read".to_string()
            })?,
        };
        let local = |name: &str| self.frame_local(program, frame, name);
        let value = {
            let reader = Reader(self);
            let types = self.types(program, &reader);

            expression::evaluate(&types, &reader, &local, expression)?
        };

        match value {
            Value::Place(place) => Ok(self.variable_of(program, expression, place)),
            Value::Pointer {
                addr, ..
            } => Ok(VariableInfo {
                name: expression.to_string(),
                value: expression::scalar_text(&Scalar::Pointer(addr)),
                type_name: "*void".into(),
                ..VariableInfo::default()
            }),
            Value::Scalar(scalar) => Ok(VariableInfo {
                name: expression.to_string(),
                value: expression::scalar_text(&scalar),
                type_name: match scalar {
                    Scalar::Bool(_) => "bool",
                    Scalar::Int(_) => "s64",
                    Scalar::Float(_) => "float64",
                    Scalar::Text(_) => "string",
                    Scalar::Pointer(_) => "*void",
                }
                .into(),
                ..VariableInfo::default()
            }),
        }
    }

    /// Whether the breakpoint condition `text` holds in the innermost frame. A condition that
    /// cannot be evaluated stops, and says why.
    pub(super) fn debug_condition(
        &mut self,
        program: &Program,
        text: &str,
    ) -> Result<bool, String> {
        let frame = self.calls.len().saturating_sub(1);
        let local = |name: &str| self.frame_local(program, frame, name);
        let reader = Reader(self);
        let types = self.types(program, &reader);

        expression::holds(&types, &reader, &local, text)
    }
}
