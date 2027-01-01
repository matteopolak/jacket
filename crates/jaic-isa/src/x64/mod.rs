//! x86-64.
pub mod block;
mod describe;
mod eval;
mod float;
mod forms;
mod general;
mod insn;
mod int;
mod mask;
mod packed;
mod plan;
mod row;
mod select;
mod sem;
mod shape;
mod system;
mod vector;

use std::collections::BTreeMap;
use std::sync::OnceLock;

pub use eval::{Flags, State, flags, run};
pub use float::*;
pub use insn::{Address, Insn, Operand};
pub use int::*;
pub use packed::*;
pub use row::{Enc, Layout, Map, NO_EXT, Pp, Row, Space, W};
pub use select::{immediate_bytes, mmx, select};
pub use sem::*;
pub use shape::{
    Arg, Class, Masking, Width, alignment, broadcast_element, lengths, masking, memory_element,
    operands, sizes,
};
pub use system::*;

pub use crate::{Fault, Memory};

/// One spelling of a row, as a block writes it (`paddd`, `vpaddd`, `lock_add`).
#[derive(Clone, Debug)]
pub struct Instruction {
    pub name: String,
    /// The CPU feature a processor needs for this spelling (`AVX2`), or `x86-64`.
    pub feature: &'static str,
    /// The spelling of the VEX and EVEX encodings.
    pub vex: bool,
    row: &'static Row,
}

impl Instruction {
    #[must_use]
    pub fn sem(&self) -> Sem {
        self.row.sem
    }

    /// The encodings this spelling may assemble to.
    pub fn encodings(&self) -> impl Iterator<Item = &'static Enc> {
        let vector = matches!(self.row.sem, Sem::Vector(_));
        let vex = self.vex;

        self.row
            .encs
            .iter()
            .filter(move |e| !vector || (e.space != Space::Legacy) == vex)
    }

    /// Operand forms, most common first, e.g. `vpaddd dst: vec, a: vec, b: vec/mem`.
    #[must_use]
    pub fn forms(&self) -> Vec<String> {
        forms::forms(&self.name, self.row.sem, self.vex)
    }

    /// One sentence on what it does.
    #[must_use]
    pub fn description(&self) -> String {
        describe::describe(&self.name, self.row.sem)
    }
}

/// Every row.
pub fn rows() -> &'static [Row] {
    static ROWS: OnceLock<Vec<Row>> = OnceLock::new();

    ROWS.get_or_init(|| {
        let mut out = Vec::new();

        general::rows(&mut out);
        mask::rows(&mut out);
        vector::rows(&mut out);
        out
    })
}

/// Whether `lock_` makes this an atomic read-modify-write.
#[must_use]
pub fn lockable(sem: Sem) -> bool {
    match sem {
        Sem::Core(op) => match op {
            Op::Xchg | Op::Xadd | Op::Cmpxchg | Op::Inc | Op::Dec | Op::Neg | Op::Not => true,
            Op::Alu(alu) => !matches!(alu, Alu::Cmp | Alu::Test),
            Op::Bt(test) => test != BitTest::Bt,
            _ => false,
        },
        Sem::Scalar(op) => matches!(op, XOp::CmpxchgPair(_)),
        Sem::Mask(..) | Sem::Vector(_) => false,
    }
}

fn table() -> &'static BTreeMap<String, Instruction> {
    static TABLE: OnceLock<BTreeMap<String, Instruction>> = OnceLock::new();

    TABLE.get_or_init(|| {
        let mut table = BTreeMap::new();
        let mut add = |name: String, feature, vex, row| {
            let instruction = Instruction {
                name: name.clone(),
                feature,
                vex,
                row,
            };
            let old = table.insert(name, instruction);

            debug_assert!(old.is_none(), "two rows for {old:?}");
        };

        for row in rows() {
            let name = row.name.as_ref();

            if let Sem::Vector(_) = row.sem {
                let legacy = row.encs.iter().find(|e| e.space == Space::Legacy);
                let vex = row.encs.iter().find(|e| e.space != Space::Legacy);

                if let Some(e) = legacy {
                    add(name.to_owned(), e.feature, false, row);
                }

                if let Some(e) = vex {
                    add(format!("v{name}"), e.feature, true, row);
                }

                continue;
            }

            let feature = row.encs[0].feature;

            add(name.to_owned(), feature, false, row);

            if lockable(row.sem) {
                add(format!("lock_{name}"), feature, false, row);
            }
        }

        table
    })
}

/// Every spelling, sorted by name.
pub fn instructions() -> impl Iterator<Item = &'static Instruction> {
    table().values()
}

/// The instruction to write instead of a name no processor has.
#[must_use]
pub fn replacement(name: &str) -> Option<&'static str> {
    let bare = name.strip_prefix('v').unwrap_or(name);

    Some(match bare {
        "psignq" => "psignd",
        "prolb" | "prolw" => "prold",
        "prorb" | "prorw" => "prord",
        "prolvb" | "prolvw" => "prolvd",
        "prorvb" | "prorvw" => "prorvd",
        "psllvb" => "psllvw",
        "psrlvb" => "psrlvw",
        "psravb" => "psravw",
        "plzcntb" | "plzcntw" => "plzcntd",
        "pconflictb" | "pconflictw" => "pconflictd",
        "rcppd" => "rcp14pd",
        "rsqrtpd" => "rsqrt14pd",
        _ => return None,
    })
}

/// Whether `name` is an AVX-512ER instruction, which no current processor has and the table
/// leaves out.
#[must_use]
pub fn is_exponential_reciprocal(name: &str) -> bool {
    let bare = name.strip_prefix('v').unwrap_or(name);

    ["rcp28", "rsqrt28", "exp2p"]
        .into_iter()
        .any(|stem| bare.starts_with(stem))
}

/// The instruction a block means by `name` (without a `.q` or `?T` suffix). A vector
/// instruction is found with or without its `v`, and `movzx` and `movsx` with any size suffix.
#[must_use]
pub fn named(name: &str) -> Option<&'static Instruction> {
    let table = table();

    if let Some(found) = table.get(name) {
        return Some(found);
    }

    // The table lists `lock_` for the instructions that can take it.
    if name.starts_with("lock_") {
        return None;
    }

    let vector = |n: &str| table.get(n).filter(|i| matches!(i.sem(), Sem::Vector(_)));

    vector(&format!("v{name}"))
        .or_else(|| name.strip_prefix('v').and_then(vector))
        .or_else(|| {
            ["movzx", "movsx"]
                .into_iter()
                .find(|&stem| name.starts_with(stem))
                .and_then(|stem| table.get(stem))
        })
}
