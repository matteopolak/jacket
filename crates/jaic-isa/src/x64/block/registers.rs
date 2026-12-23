//! Which operands of a line can be vector registers.
use super::{Config, spelled};
use crate::x64::{Arg, Class, Instruction, Sem, ShaOp, VOp, operands};

/// Whether some form of `instruction` with `count` operands takes a vector register as
/// operand `position`, so that an array or union variable there can be one.
#[must_use]
pub fn takes_vector_register(
    instruction: &'static Instruction,
    config: Config,
    count: usize,
    position: usize,
) -> bool {
    let instruction = spelled(instruction, config.vex);

    // The selector the legacy blends and `sha256rnds2` take in `xmm0` is written third and is
    // in no encoding's shape.
    let selector = count == 3
        && match instruction.sem() {
            Sem::Vector(VOp::BlendVar(_)) => !config.vex,
            Sem::Vector(VOp::Sha(ShaOp::Sha256Rnds2)) => true,
            _ => false,
        };

    if selector && position == 2 {
        return true;
    }

    let count = if selector {
        2
    } else {
        count
    };

    instruction.encodings().any(|enc| {
        let shape = operands(instruction.sem(), enc);

        shape.len() == count
            && matches!(
                shape.get(position),
                Some(Arg::Reg(Class::Vec, _) | Arg::RegMem(Class::Vec, ..))
            )
    })
}
