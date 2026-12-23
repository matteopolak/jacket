//! What the debug information needs of one wasm function: the line rows (`Inst::Loc` at wasm
//! code offsets, which count from the function's body, its locals first), where each named
//! variable lives in the frame, and the local holding the frame's base (`DW_AT_frame_base` is
//! that local, as `DW_OP_WASM_location`).
//!
//! A variable is a slot (at its frame offset), or lies at a constant offset from a parameter (an
//! aggregate passed by pointer): that address is stored in a frame cell in the prologue, which
//! the record names with "holds its address". Other variables have no home and are left out.
use jaic::ir::{Func, Inst, SlotId, Val};
use jaic_object::WasmTy;

use super::{Lower, int_ops};
use crate::wasm::emit::{Emit, Mem};

/// Where a named variable lives.
#[derive(Clone, Copy)]
enum Home {
    Slot(SlotId),
    /// The frame cell of the parameter, by its index in `State::cells`.
    Cell(usize),
    None,
}

/// What is collected while the function is lowered.
pub(super) struct State {
    locs: Vec<jaic_dwarf::SrcLoc>,
    /// (code offset, index into `locs`) of each `Inst::Loc`.
    lines: Vec<(u32, u32)>,
    homes: Vec<Home>,
    /// The cells of the variables reached through a parameter.
    cells: Vec<Cell>,
}

/// A frame cell holding the address of a variable: `param` plus `add`.
#[derive(Clone, Copy)]
struct Cell {
    param: u32,
    add: i64,
    /// The cell's frame offset.
    at: u64,
}

/// The debug record parts of a lowered function, in body offsets.
pub struct Debug {
    pub locs: Vec<jaic_dwarf::SrcLoc>,
    pub ranges: Vec<(u32, u32, u32)>,
    pub vars: Vec<Option<(i64, bool)>>,
    pub size: u32,
    pub frame_size: u32,
    pub frame_local: Option<u32>,
}

impl State {
    /// The plan for `original`, the function as the front end made it (its `debug` names the
    /// variables); `params` is how many IR parameters it has.
    pub(super) fn new(original: &Func, params: u32) -> State {
        let mut homes = Vec::new();
        let mut cells = Vec::new();

        if let Some(debug) = original.debug.as_deref() {
            let mut slot_of: Vec<(u32, SlotId)> = Vec::new();

            for block in &original.blocks {
                for inst in &block.insts {
                    if let Inst::SlotAddr {
                        dst,
                        slot,
                    } = inst
                    {
                        slot_of.push((dst.0, *slot));
                    }
                }
            }

            slot_of.sort_unstable_by_key(|s| s.0);

            let mut seen: Vec<(&str, u32, u32, u32, u32)> = Vec::new();

            for var in &debug.vars {
                let key = (var.name.as_str(), var.scope, var.line, var.col, var.arg);

                if seen.contains(&key) {
                    homes.push(Home::None);
                    continue;
                }

                seen.push(key);

                let home = match slot_of.binary_search_by_key(&var.addr.0, |s| s.0) {
                    Ok(at) => Home::Slot(slot_of[at].1),
                    Err(_) => match from_param(original, var.addr, params) {
                        Some((param, add)) => {
                            cells.push(Cell {
                                param,
                                add,
                                at: 0,
                            });
                            Home::Cell(cells.len() - 1)
                        }
                        None => Home::None,
                    },
                };

                homes.push(home);
            }
        }

        State {
            locs: Vec::new(),
            lines: Vec::new(),
            homes,
            cells,
        }
    }
}

/// `addr` as a parameter and a constant offset from it, when it is one.
fn from_param(func: &Func, addr: Val, params: u32) -> Option<(u32, i64)> {
    let def = |v: Val| {
        func.blocks.iter().flat_map(|b| &b.insts).find(|i| match i {
            Inst::PtrAdd {
                dst, ..
            }
            | Inst::IConst {
                dst, ..
            } => *dst == v,
            _ => false,
        })
    };

    if addr.0 < params {
        return Some((addr.0, 0));
    }

    let Some(&Inst::PtrAdd {
        base,
        offset,
        ..
    }) = def(addr)
    else {
        return None;
    };
    let Some(&Inst::IConst {
        value, ..
    }) = def(offset)
    else {
        return None;
    };

    (base.0 < params).then_some((base.0, value as i64))
}

impl<E: Emit> Lower<'_, '_, E> {
    /// Reserves the frame cells from `off` on; returns the offset after them.
    pub(super) fn debug_cells(&mut self, mut off: u64) -> u64 {
        let size = if self.ptr == WasmTy::I64 {
            8
        } else {
            4
        };

        if let Some(state) = &mut self.debug {
            for cell in &mut state.cells {
                off = off.next_multiple_of(8);
                cell.at = off;
                off += size;
            }
        }

        off
    }

    /// Stores each parameter a variable's address is in into its cell (after the prologue).
    pub(super) fn debug_store_cells(&mut self) {
        let Some(state) = &self.debug else {
            return;
        };
        let cells = state.cells.clone();
        let store = if self.ptr == WasmTy::I64 {
            Mem::I64Store
        } else {
            Mem::I32Store
        };

        for cell in cells {
            let local = self.s.info[cell.param as usize].local;

            self.e.local_get(self.fp);
            self.e.local_get(local);

            if cell.add != 0 {
                self.ptr_const(cell.add);
                self.e.op(int_ops(self.ptr).add);
            }

            self.e.mem(store, cell.at);
        }
    }

    /// An `Inst::Loc`: a line row from the current code offset.
    pub(super) fn debug_line(&mut self, inst: &Inst) {
        let pos = self.e.pos();
        let Some(state) = &mut self.debug else {
            return;
        };
        let Inst::Loc {
            line,
            col,
            file,
            scope,
        } = *inst
        else {
            return;
        };

        state.lines.push((pos, state.locs.len() as u32));
        state.locs.push(jaic_dwarf::SrcLoc {
            file,
            line,
            col,
            scope,
        });
    }

    /// The record parts, after `Emit::finish`.
    pub(super) fn debug_finish(&mut self) -> Option<Debug> {
        let state = self.debug.take()?;
        let base = self.e.body_start();
        let end = self.e.pos();
        let mut ranges = Vec::with_capacity(state.lines.len());

        for (i, &(start, n)) in state.lines.iter().enumerate() {
            let stop = state.lines.get(i + 1).map_or(end, |&(next, _)| next);

            if start < stop {
                ranges.push((base + start, base + stop, n));
            }
        }

        let vars = state
            .homes
            .iter()
            .map(|h| match *h {
                Home::Slot(s) => Some((self.s.slot_off[s.0 as usize] as i64, false)),
                Home::Cell(c) => Some((state.cells[c].at as i64, true)),
                Home::None => None,
            })
            .collect();

        Some(Debug {
            locs: state.locs,
            ranges,
            vars,
            // The code, and the final `end`.
            size: base + end + 1,
            frame_size: self.frame as u32,
            frame_local: (self.fp != super::NONE).then_some(self.fp),
        })
    }
}
