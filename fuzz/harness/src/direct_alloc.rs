//! The `direct` backend's register allocator (crates/jaic-direct/src/func/alloc.rs) on a random
//! function the input chooses: what it asks the target to emit, executed symbolically, gives every
//! operand the IR value it names. The generator and checker are the allocator tests' own.
#[path = "../../../crates/jaic-direct/tests/alloc_check/mod.rs"]
mod alloc_check;

use alloc_check::{Rng, Style, check, generate, lower};
use jaic_direct::func::alloc::Greedy;
use jaic_direct::func::analysis::Analysis;

pub fn direct_alloc(data: &[u8]) {
    let Some((&shape, rest)) = data.split_first() else {
        return;
    };
    let k = 2 + usize::from(shape % 5);
    let style = Style {
        k,
        tight: k >= 4 && shape & 0x10 != 0,
        careless: shape & 0x20 != 0,
    };
    let mut rng = Rng::from_bytes(rest);
    let generated = generate(&mut rng);
    let mut analysis = Analysis::default();
    let rec = lower::<Greedy<'_>>(&generated.func, &mut analysis, style);

    if let Err(e) = check(&generated.func, &rec, k) {
        panic!("{e}\n{:#?}", generated.func);
    }
}
