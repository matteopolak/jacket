//! Encoding and printing the instructions of the `jaic-isa` table.
use jaic_isa::x64::block::round_decoration;
pub use jaic_isa::x64::{Address, Insn, Operand, mmx, select};
use jaic_isa::x64::{
    Arg, Class, Layout, Map, NO_EXT, Pp, Sem, Space, VOp, W, broadcast_element, immediate_bytes,
    operands,
};

/// The operands that go into the instruction's bytes, split into registers and memory on one
/// side and immediates on the other.
fn split(insn: &Insn<'_>) -> (Vec<Operand>, Vec<(i64, u16)>) {
    let shape = operands(insn.instruction.sem(), insn.enc);
    let mut places = Vec::new();
    let mut immediates = Vec::new();

    for (&arg, &operand) in shape.iter().zip(insn.operands) {
        match (arg, operand) {
            (Arg::Cl | Arg::One, _) => {}
            (Arg::Imm(bytes), Operand::Imm(value)) => {
                immediates.push((value, immediate_bytes(bytes, insn.size)));
            }
            _ => places.push(operand),
        }
    }

    (places, immediates)
}

/// Which operand goes where.
#[derive(Default)]
struct Placed {
    /// `ModRM.reg`: a register number or the `/digit`.
    reg: u8,
    rm: Option<Operand>,
    vvvv: u8,
    /// The fourth register, in the immediate's high nibble.
    is4: Option<u8>,
    /// A register added to the opcode.
    opcode: u8,
}

fn number(operand: Operand) -> u8 {
    match operand {
        Operand::Gpr(n) | Operand::Vec(n) | Operand::Mask(n) => n,
        Operand::Mem(_) | Operand::Imm(_) => 0,
    }
}

fn place(insn: &Insn<'_>, places: &[Operand]) -> Placed {
    let ext = if insn.enc.ext == NO_EXT {
        0
    } else {
        insn.enc.ext
    };
    let mut p = Placed::default();
    let last = places.len().saturating_sub(1);

    match insn.enc.layout {
        Layout::Def => {
            if let Some(&first) = places.first() {
                p.reg = number(first);
                p.rm = places.get(last).copied();

                if places.len() == 3 {
                    p.vvvv = number(places[1]);
                }
            }
        }
        Layout::Mr => {
            p.rm = places.first().copied();
            p.reg = places.get(last).map_or(0, |&o| number(o));

            if places.len() == 3 {
                p.vvvv = number(places[1]);
            }
        }
        Layout::Rmv => {
            p.reg = number(places[0]);
            p.rm = Some(places[1]);
            p.vvvv = number(places[2]);
        }
        Layout::Vm => {
            p.reg = ext;

            if places.len() == 2 {
                p.vvvv = number(places[0]);
                p.rm = Some(places[1]);
            } else {
                p.rm = places.first().copied();
            }
        }
        Layout::M => {
            p.reg = ext;
            p.rm = places.first().copied();
        }
        Layout::O => p.opcode = places.first().map_or(0, |&o| number(o)),
        Layout::Zo | Layout::Str => {}
        Layout::Is4 => {
            p.reg = number(places[0]);
            p.vvvv = number(places[1]);
            p.rm = Some(places[2]);
            p.is4 = Some(number(places[3]));
        }
        Layout::Vsib => {
            if matches!(places[0], Operand::Mem(_)) {
                p.rm = Some(places[0]);
                p.reg = number(places[1]);
            } else {
                p.reg = number(places[0]);
                p.rm = Some(places[1]);
                p.vvvv = places.get(2).map_or(0, |&o| number(o));
            }
        }
    }

    p
}

/// The register extension bits of the `rm` operand: (`X`, `B`).
fn rm_bits(rm: Option<Operand>) -> (u8, u8) {
    match rm {
        Some(Operand::Mem(a)) => (
            a.index.map_or(0, |(i, _)| (i >> 3) & 1),
            a.base.map_or(0, |b| (b >> 3) & 1),
        ),
        // Under EVEX a register's fifth bit travels in `X`.
        Some(o) => ((number(o) >> 4) & 1, (number(o) >> 3) & 1),
        None => (0, 0),
    }
}

/// Writes `ModRM`, `SIB` and the displacement. `short` allows a one-byte displacement (EVEX
/// scales it by the operand's size, which this encoder avoids by writing four bytes).
fn modrm(out: &mut Vec<u8>, reg: u8, rm: Operand, short: bool) -> Option<usize> {
    let reg = (reg & 7) << 3;

    let Operand::Mem(address) = rm else {
        out.push(0xc0 | reg | (number(rm) & 7));
        return None;
    };

    if address.rip {
        out.push(reg | 5);

        let at = out.len();

        out.extend(address.disp.to_le_bytes());

        return Some(at);
    }

    let sib = |base: u8| {
        let (index, scale) = address.index.unwrap_or((4, 1));
        let scale = match scale {
            2 => 1,
            4 => 2,
            8 => 3,
            _ => 0,
        };

        (scale << 6) | ((index & 7) << 3) | (base & 7)
    };
    let Some(base) = address.base else {
        out.extend([reg | 4, sib(5)]);
        out.extend(address.disp.to_le_bytes());

        return None;
    };

    let needs_sib = address.index.is_some() || base & 7 == 4;
    let mode = if address.disp == 0 && base & 7 != 5 {
        0
    } else if i8::try_from(address.disp).is_ok() && (short || address.disp == 0) {
        1
    } else {
        2
    };

    out.push(
        (mode << 6)
            | reg
            | if needs_sib {
                4
            } else {
                base & 7
            },
    );

    if needs_sib {
        out.push(sib(base));
    }

    match mode {
        1 => out.push(address.disp.to_le_bytes()[0]),
        2 => out.extend(address.disp.to_le_bytes()),
        _ => {}
    }

    None
}

fn pp_bits(pp: Pp) -> u8 {
    match pp {
        Pp::Np => 0,
        Pp::P66 => 1,
        Pp::F3 => 2,
        Pp::F2 => 3,
    }
}

fn map_bits(map: Map) -> u8 {
    match map {
        Map::One => 0,
        Map::M0F => 1,
        Map::M38 => 2,
        Map::M3A => 3,
    }
}

/// `REX.W`, `VEX.W` or `EVEX.W`.
fn wide(insn: &Insn<'_>) -> bool {
    use jaic_isa::x64::Conv;

    match insn.instruction.sem() {
        // `cmpxchg8b` compares eight bytes without `REX.W`.
        Sem::Scalar(jaic_isa::x64::XOp::CmpxchgPair(_)) => insn.enc.w == W::W1,
        Sem::Core(_) | Sem::Scalar(_) => insn.enc.w == W::W1 || insn.size == 8,
        Sem::Mask(..) => insn.enc.w == W::W1,
        Sem::Vector(VOp::Cvt(Conv::GprToScalar(..) | Conv::ScalarToGpr(..))) => insn.size == 8,
        Sem::Vector(_) => insn.enc.w == W::W1,
    }
}

/// Where [`encode_into`] put an instruction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Encoded {
    /// The offset in the buffer of the four displacement bytes of an [`Address::relative`]
    /// operand.
    pub rip_disp32: Option<usize>,
    /// The offset just past the instruction, which the processor takes a relative
    /// displacement from: an immediate may follow the displacement.
    pub end: usize,
}

/// The instruction's bytes.
#[must_use]
pub fn encode(insn: &Insn<'_>) -> Vec<u8> {
    let mut out = Vec::new();

    encode_into(insn, &mut out);
    out
}

/// [`encode`], appended to `out`. Pick the encoding once with [`select`] and keep it: nothing
/// is looked up here.
pub fn encode_into(insn: &Insn<'_>, out: &mut Vec<u8>) -> Encoded {
    let enc = insn.enc;
    let sem = insn.instruction.sem();
    let (places, immediates) = split(insn);
    let p = place(insn, &places);
    let w = u8::from(wide(insn));
    let r = (p.reg >> 3) & 1;
    let (x, b) = rm_bits(p.rm);
    let b = b | (p.opcode >> 3);
    let byte_form = insn.size == 1 && enc.byte;
    let opcode = (enc.op - u8::from(byte_form)) + (p.opcode & 7);
    let mut rip_disp32 = None;

    match enc.space {
        Space::Legacy => {
            if insn.instruction.name.starts_with("lock_") {
                out.push(0xf0);
            }

            let general = matches!(sem, Sem::Core(_) | Sem::Scalar(_));

            if general && insn.size == 2 {
                out.push(0x66);
            }

            match enc.pp {
                Pp::P66 if insn.length != 8 => out.push(0x66),
                Pp::F3 => out.push(0xf3),
                Pp::F2 => out.push(0xf2),
                Pp::Np | Pp::P66 => {}
            }

            let rex = (w << 3) | (r << 2) | (x << 1) | b;

            if rex != 0 || uses_new_byte_register(insn) {
                out.push(0x40 | rex);
            }

            match enc.map {
                Map::One => {}
                Map::M0F => out.push(0x0f),
                Map::M38 => out.extend([0x0f, 0x38]),
                Map::M3A => out.extend([0x0f, 0x3a]),
            }
        }
        Space::Vex => {
            let l = u8::from(insn.length == 32 && matches!(sem, Sem::Vector(_)) || enc.l1);

            out.extend([
                0xc4,
                ((r ^ 1) << 7) | ((x ^ 1) << 6) | ((b ^ 1) << 5) | map_bits(enc.map),
                (w << 7) | ((!p.vvvv & 15) << 3) | (l << 2) | pp_bits(enc.pp),
            ]);
        }
        Space::Evex => {
            let r2 = (p.reg >> 4) & 1;
            // `V'` is the fifth bit of `vvvv`, or of a gather's index register.
            let v2 = match p.rm {
                Some(Operand::Mem(a)) if enc.layout == Layout::Vsib => {
                    a.index.map_or(0, |(i, _)| (i >> 4) & 1)
                }
                _ => (p.vvvv >> 4) & 1,
            };
            // With `EVEX.b` on registers, the length bits are the rounding mode.
            let length = match (insn.round, insn.length) {
                (Some(mode), _) => mode,
                (None, 32) => 1,
                (None, 64) => 2,
                _ => 0,
            };
            let (aaa, zero) = insn.mask.map_or((0, 0), |(k, z)| (k & 7, u8::from(z)));
            let b_bit = u8::from(insn.broadcast || insn.round.is_some());

            out.extend([
                0x62,
                ((r ^ 1) << 7)
                    | ((x ^ 1) << 6)
                    | ((b ^ 1) << 5)
                    | ((r2 ^ 1) << 4)
                    | map_bits(enc.map),
                (w << 7) | ((!p.vvvv & 15) << 3) | 4 | pp_bits(enc.pp),
                (zero << 7) | (length << 5) | (b_bit << 4) | ((v2 ^ 1) << 3) | aaa,
            ]);
        }
    }

    out.push(opcode);

    if enc.layout == Layout::Zo && enc.ext != NO_EXT {
        out.push(enc.ext);
    }

    if let Some(rm) = p.rm {
        rip_disp32 = modrm(out, p.reg, rm, enc.space != Space::Evex);
    }

    if let Some(register) = p.is4 {
        out.push(register << 4);
    }

    for (value, bytes) in immediates {
        out.extend(&value.to_le_bytes()[..usize::from(bytes)]);
    }

    Encoded {
        rip_disp32,
        end: out.len(),
    }
}

/// `spl`, `bpl`, `sil` and `dil` need a `REX` prefix.
fn uses_new_byte_register(insn: &Insn<'_>) -> bool {
    let shape = operands(insn.instruction.sem(), insn.enc);

    shape.iter().zip(insn.operands).any(|(arg, operand)| {
        let bytes = match arg {
            Arg::Reg(Class::Gpr, width) | Arg::RegMem(Class::Gpr, width, _) => {
                width.bytes(insn.size, insn.length)
            }
            _ => 0,
        };

        bytes == 1 && matches!(operand, Operand::Gpr(4..=7))
    })
}

fn gpr_name(register: u8, bytes: u16) -> String {
    const LOW: [&str; 8] = ["ax", "cx", "dx", "bx", "sp", "bp", "si", "di"];
    let at = usize::from(register & 15);

    if at < 8 {
        match bytes {
            1 if at < 4 => format!("{}l", &LOW[at][..1]),
            1 => format!("{}l", LOW[at]),
            2 => LOW[at].to_owned(),
            4 => format!("e{}", LOW[at]),
            _ => format!("r{}", LOW[at]),
        }
    } else {
        let suffix = match bytes {
            1 => "b",
            2 => "w",
            4 => "d",
            _ => "",
        };
        format!("r{at}{suffix}")
    }
}

fn vector_name(register: u8, bytes: u16, mmx: bool) -> String {
    let file = match bytes {
        _ if mmx => "mm",
        64 => "zmm",
        32 => "ymm",
        _ => "xmm",
    };

    format!("{file}{register}")
}

fn size_keyword(bytes: u16) -> &'static str {
    match bytes {
        1 => "byte ptr ",
        2 => "word ptr ",
        4 => "dword ptr ",
        8 => "qword ptr ",
        16 => "xmmword ptr ",
        32 => "ymmword ptr ",
        64 => "zmmword ptr ",
        _ => "",
    }
}

/// What to write for a register instead of its name: asked with whether it is a vector
/// register, its number and the bytes the operand takes of it.
pub type Names<'a> = dyn Fn(bool, u8, u16) -> Option<String> + 'a;

fn named_gpr(names: &Names<'_>, register: u8, bytes: u16) -> String {
    names(false, register, bytes).unwrap_or_else(|| gpr_name(register, bytes))
}

fn named_vector(names: &Names<'_>, register: u8, bytes: u16, mmx: bool) -> String {
    (!mmx)
        .then(|| names(true, register, bytes))
        .flatten()
        .unwrap_or_else(|| vector_name(register, bytes, mmx))
}

fn address_text(address: Address, index_bytes: Option<u16>, names: &Names<'_>) -> String {
    let mut parts = Vec::new();

    if address.rip {
        parts.push("rip".to_owned());
    }

    if let Some(base) = address.base {
        parts.push(named_gpr(names, base, 8));
    }

    if let Some((index, scale)) = address.index {
        let name = match index_bytes {
            Some(bytes) => named_vector(names, index, bytes, false),
            None => named_gpr(names, index, 8),
        };

        parts.push(format!("{name}*{scale}"));
    }

    if address.disp != 0 || parts.is_empty() {
        parts.push(address.disp.to_string());
    }

    format!("[{}]", parts.join(" + "))
}

/// The mnemonic as assemblers spell it.
fn mnemonic(insn: &Insn<'_>) -> String {
    let name = insn.instruction.name.as_str();

    if let Some(base) = name.strip_prefix("lock_") {
        return format!("lock {base}");
    }

    if insn.enc.layout == Layout::Str {
        let suffix = match insn.size {
            1 => 'b',
            2 => 'w',
            4 => 'd',
            _ => 'q',
        };

        return match name.split_once('_') {
            Some((prefix, stem)) => format!("{prefix} {stem}{suffix}"),
            None => format!("{name}{suffix}"),
        };
    }

    // EVEX names the element size of these; the plain spelling is the qword form.
    if insn.enc.space == Space::Evex {
        match name {
            "vmovdqa" | "vmovdqu" => return format!("{name}64"),
            "vpand" | "vpandn" | "vpor" | "vpxor" => return format!("{name}q"),
            _ => {}
        }
    }

    match name {
        "crc32d" | "crc32q" => "crc32".to_owned(),
        "sal" => "shl".to_owned(),
        "xlat" => "xlatb".to_owned(),
        _ if matches!(insn.instruction.sem(), Sem::Vector(VOp::Pclmul(Some(_)))) => {
            name.replace(&name[name.len() - "lqlqdq".len()..], "qdq")
        }
        _ => name.to_owned(),
    }
}

/// The instruction in Intel syntax, as `llvm-mc` reads it.
#[must_use]
pub fn text(insn: &Insn<'_>) -> String {
    text_named(insn, &|_, _, _| None)
}

/// [`text`], with the registers `names` answers for written its way: a backend's placeholders.
#[must_use]
pub fn text_named(insn: &Insn<'_>, names: &Names<'_>) -> String {
    let sem = insn.instruction.sem();
    let shape = operands(sem, insn.enc);
    let mmx = insn.length == 8;
    let mut args = Vec::new();

    for (&arg, &operand) in shape.iter().zip(insn.operands) {
        let bytes = |width: jaic_isa::x64::Width| width.bytes(insn.size, insn.length);

        args.push(match (arg, operand) {
            (Arg::Cl, _) => "cl".to_owned(),
            (Arg::One, _) => "1".to_owned(),
            (Arg::Imm(_), Operand::Imm(value)) => value.to_string(),
            (Arg::Vsib(index, element), Operand::Mem(a)) => format!(
                "{}{}",
                size_keyword(element),
                address_text(a, Some(bytes(index).max(16)), names)
            ),
            (Arg::Mem(width) | Arg::RegMem(_, _, width), Operand::Mem(a)) => {
                let keyword = if matches!(sem, Sem::Core(jaic_isa::x64::Op::Lea)) {
                    ""
                } else if mmx && !matches!(sem, Sem::Vector(VOp::MovScalarInt(_))) {
                    // An MMX source is 64 bits, or 32 for the low-half unpacks. `movd` and
                    // `movq` say their own width.
                    let unpacks_low = matches!(sem, Sem::Vector(VOp::Unpack(false, _)));

                    size_keyword(if unpacks_low {
                        4
                    } else {
                        8
                    })
                } else {
                    size_keyword(bytes(width))
                };

                if insn.broadcast {
                    let element = broadcast_element(sem, insn.enc);

                    format!(
                        "{}{}{{1to{}}}",
                        size_keyword(element),
                        address_text(a, None, names),
                        bytes(width) / element.max(1)
                    )
                } else {
                    format!("{keyword}{}", address_text(a, None, names))
                }
            }
            (Arg::Reg(_, width) | Arg::RegMem(_, width, _), Operand::Gpr(n)) => {
                named_gpr(names, n, bytes(width))
            }
            (Arg::Reg(_, width) | Arg::RegMem(_, width, _), Operand::Vec(n)) => {
                named_vector(names, n, bytes(width), mmx)
            }
            (_, Operand::Mask(n)) => format!("k{n}"),
            other => unreachable!("an operand the shape does not take: {other:?}"),
        });
    }

    if let (Some((k, zero)), Some(first)) = (insn.mask, args.first_mut()) {
        first.push_str(&format!(" {{k{k}}}"));

        if zero {
            first.push_str(" {z}");
        }
    }

    if let Some(mode) = insn.round {
        // Before an integer source, after every other operand.
        let integer = matches!(insn.operands.last(), Some(Operand::Gpr(_)));
        let at = args.len() - usize::from(integer);

        args.insert(at, round_decoration(sem, mode).to_owned());
    }

    let mnemonic = mnemonic(insn);

    if args.is_empty() {
        mnemonic
    } else {
        format!("{mnemonic} {}", args.join(", "))
    }
}
