//! Gathers, scatters, masked loads and stores, and compress and expand: the instructions
//! that touch memory element by element.
use super::{Bytes, Fault, Operand, Run, lane, set_lane, signed};

/// The vector index register and address of a gather's or scatter's memory operand.
fn elements(run: &Run, at: usize, index: usize, size: usize) -> Vec<u64> {
    let Operand::Mem(address) = run.operand(at) else {
        return Vec::new();
    };
    let register = address.index.map_or(0, |(r, _)| usize::from(r));
    let indices: Bytes = run.state.vector[register];
    // The wider of index and element decides how many fit.
    let count = usize::from(run.insn.length) / index.max(size);

    (0..count)
        .map(|i| {
            let value = signed(lane(&indices, index, i), index).cast_unsigned();
            run.address(address, Some(value))
        })
        .collect()
}

fn widths(index: u64, size: u64) -> (usize, usize) {
    (
        usize::try_from(index).unwrap_or(8),
        usize::try_from(size).unwrap_or(8),
    )
}

pub(super) fn gather(run: &mut Run, index: u64, size: u64) -> Result<(), Fault> {
    let (index, size) = widths(index, size);
    let addresses = elements(run, 1, index, size);
    let mut out = run.read(0)?;
    // `EVEX` takes a mask register, `VEX` the signs of a vector's elements.
    let vector_mask = if run.insn.mask.is_none() {
        Some(run.read(2)?)
    } else {
        None
    };
    let selected = run.lane_mask();

    for (i, &address) in addresses.iter().enumerate() {
        let take = vector_mask.as_ref().map_or(selected >> i & 1 != 0, |m| {
            m[i * size + size - 1] & 0x80 != 0
        });

        if take {
            let element = run.load(address, size)?;

            set_lane(&mut out, size, i, lane(&element, size, 0));
        }
    }

    // Elements past the last index are cleared.
    out[addresses.len() * size..].fill(0);
    run.write(0, &out)?;

    match run.insn.mask {
        Some((k, _)) => run.state.mask[usize::from(k)] = 0,
        None => run.write(2, &[0; 64])?,
    }

    Ok(())
}

pub(super) fn scatter(run: &mut Run, index: u64, size: u64) -> Result<(), Fault> {
    let (index, size) = widths(index, size);
    let addresses = elements(run, 0, index, size);
    let values = run.read(1)?;
    let selected = run.lane_mask();

    for (i, &address) in addresses.iter().enumerate() {
        if selected >> i & 1 != 0 {
            run.store(address, &values[i * size..(i + 1) * size])?;
        }
    }

    if let Some((k, _)) = run.insn.mask {
        run.state.mask[usize::from(k)] = 0;
    }

    Ok(())
}

/// `maskmovps` and `pmaskmovd`: the signs of the second operand's elements pick which to move.
pub(super) fn mask_move(run: &mut Run, size: usize) -> Result<(), Fault> {
    let selector = run.read(1)?;
    let chosen = |i: usize| selector[i * size + size - 1] & 0x80 != 0;
    let storing = matches!(run.operand(0), Operand::Mem(_));
    let count = usize::from(run.insn.length) / size;
    let address = run.address_of(if storing {
        0
    } else {
        2
    });
    let at = |i: usize| address.wrapping_add(u64::try_from(i * size).unwrap_or(0));

    if storing {
        let values = run.read(2)?;

        for i in (0..count).filter(|&i| chosen(i)) {
            run.store(at(i), &values[i * size..(i + 1) * size])?;
        }

        return Ok(());
    }

    let mut out = [0; 64];

    for i in (0..count).filter(|&i| chosen(i)) {
        let element = run.load(at(i), size)?;

        set_lane(&mut out, size, i, lane(&element, size, 0));
    }

    run.write(0, &out)
}

/// Packs the selected elements together at the bottom.
pub(super) fn compress(run: &mut Run, size: usize) -> Result<(), Fault> {
    let a = run.read(1)?;
    let selected = run.lane_mask();
    let count = usize::from(run.insn.length) / size;
    let kept: Vec<u64> = (0..count)
        .filter(|&i| selected >> i & 1 != 0)
        .map(|i| lane(&a, size, i))
        .collect();

    if matches!(run.operand(0), Operand::Mem(_)) {
        let address = run.address_of(0);

        for (i, value) in kept.iter().enumerate() {
            let at = address.wrapping_add(u64::try_from(i * size).unwrap_or(0));

            run.store(at, &value.to_le_bytes()[..size])?;
        }

        return Ok(());
    }

    let zero = run.insn.mask.is_some_and(|(_, zero)| zero);
    let mut out = if zero {
        [0; 64]
    } else {
        run.read(0)?
    };

    for (i, &value) in kept.iter().enumerate() {
        set_lane(&mut out, size, i, value);
    }

    if zero {
        out[kept.len() * size..].fill(0);
    }

    run.write(0, &out)
}

/// Deals the low elements of the source out to the selected places.
pub(super) fn expand(run: &mut Run, size: usize) -> Result<(), Fault> {
    let selected = run.lane_mask();
    let count = usize::from(run.insn.length) / size;
    let zero = run.insn.mask.is_some_and(|(_, zero)| zero);
    let mut out = if zero {
        [0; 64]
    } else {
        run.read(0)?
    };
    let source = match run.operand(1) {
        Operand::Mem(_) => None,
        _ => Some(run.read(1)?),
    };
    let address = run.address_of(1);

    for (next, i) in (0..count).filter(|&i| selected >> i & 1 != 0).enumerate() {
        let value = if let Some(a) = &source {
            lane(a, size, next)
        } else {
            let at = address.wrapping_add(u64::try_from(next * size).unwrap_or(0));
            lane(&run.load(at, size)?, size, 0)
        };

        set_lane(&mut out, size, i, value);
    }

    run.write(0, &out)
}
