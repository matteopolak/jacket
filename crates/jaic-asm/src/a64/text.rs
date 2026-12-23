//! The assembly printer: GNU `as` syntax for `AArch64`.
use std::fmt::Write;

use jaic_object::SymId;

use super::neon;
use super::{
    AddSub, Barrier, Cond, Emit, Extend, FArith, Fpr, Gpr, Logic, Mem, Neon, Rint, ShiftOp, Size,
    Width,
};
use crate::{AsmError, Code, Label, Prec, Product};

const CONDS: [&str; 16] = [
    "eq", "ne", "hs", "lo", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le", "al", "nv",
];

/// The register name of `r` as a `size` register; 31 is the zero register unless `sp`.
fn reg(size: Size, r: Gpr, sp: bool) -> String {
    match (size, r.0) {
        (Size::X, 31) if sp => "sp".into(),
        (Size::W, 31) if sp => "wsp".into(),
        (Size::X, 31) => "xzr".into(),
        (Size::W, 31) => "wzr".into(),
        (Size::X, n) => format!("x{n}"),
        (Size::W, n) => format!("w{n}"),
    }
}

/// The register size a memory access of `width` moves through.
fn size_of(width: Width) -> Size {
    if width == Width::B8 {
        Size::X
    } else {
        Size::W
    }
}

fn fr(p: Prec, r: Fpr) -> String {
    match p {
        Prec::F32 => format!("s{}", r.0),
        Prec::F64 => format!("d{}", r.0),
    }
}

fn fwidth(width: Width, r: Fpr) -> String {
    match width {
        Width::B4 => format!("s{}", r.0),
        Width::B8 => format!("d{}", r.0),
        Width::B16 => format!("q{}", r.0),
        Width::B1 => format!("b{}", r.0),
        Width::B2 => format!("h{}", r.0),
    }
}

/// The `b`/`h` suffix of a byte or halfword access.
fn sub(width: Width) -> &'static str {
    match width {
        Width::B1 => "b",
        Width::B2 => "h",
        _ => "",
    }
}

fn shift_of(width: Width) -> u32 {
    width.bytes().trailing_zeros()
}

/// Prints arm64 as GNU assembly. Labels are `.L<unit>_<n>`.
pub struct Text<'a> {
    names: &'a dyn Fn(SymId, &mut String),
    unit: u32,
    out: String,
    labels: u32,
    count: u32,
    /// Where each frame-size placeholder pair starts.
    patches: Vec<usize>,
    /// Mach-O relocation operators (`sym@PAGE`) instead of ELF and COFF ones (`:lo12:sym`).
    mach_o: bool,
}

const HIGH: &str = "@FRAME_HI@";
const LOW: &str = "@FRAME_LO@";

impl<'a> Text<'a> {
    /// A printer that names symbols through `names` and numbers its labels from `unit`.
    pub fn new(names: &'a dyn Fn(SymId, &mut String), unit: u32) -> Self {
        Self {
            names,
            unit,
            out: String::new(),
            labels: 0,
            count: 0,
            patches: Vec::new(),
            mach_o: false,
        }
    }

    /// The same printer, spelling symbol references as Mach-O assemblers read them.
    #[must_use]
    pub fn mach_o(mut self) -> Self {
        self.mach_o = true;
        self
    }

    fn sym(&self, sym: SymId) -> String {
        let mut name = String::new();

        (self.names)(sym, &mut name);
        name
    }

    fn mem(&self, width: Width, m: Mem) -> String {
        match m {
            Mem::Offset {
                base,
                disp: 0,
            } => format!("[{}]", reg(Size::X, base, true)),
            Mem::Offset {
                base,
                disp,
            } => format!("[{}, #{disp}]", reg(Size::X, base, true)),
            Mem::Indexed {
                base,
                index,
                extend,
                scaled,
            } => {
                let shift = if scaled {
                    shift_of(width)
                } else {
                    0
                };
                let (size, name) = match extend {
                    Extend::Uxtw => (Size::W, "uxtw"),
                    Extend::Sxtw => (Size::W, "sxtw"),
                    Extend::Sxtx => (Size::X, "sxtx"),
                    Extend::Lsl => (Size::X, "lsl"),
                };

                format!(
                    "[{}, {}, {name} #{shift}]",
                    reg(Size::X, base, true),
                    reg(size, index, false)
                )
            }
            Mem::Pre {
                base,
                disp,
            } => format!("[{}, #{disp}]!", reg(Size::X, base, true)),
            Mem::Post {
                base,
                disp,
            } => format!("[{}], #{disp}", reg(Size::X, base, true)),
        }
    }

    fn line(&mut self, text: std::fmt::Arguments<'_>) {
        self.out.push('\t');
        let _ = self.out.write_fmt(text);

        self.out.push('\n');
        self.count += 1;
    }

    fn name_of(&self, label: Label) -> String {
        format!(".L{}_{}", self.unit, label.index())
    }
}

impl Code for Text<'_> {
    fn pos(&self) -> u32 {
        self.count
    }

    fn label(&mut self) -> Label {
        self.labels += 1;
        Label::new(self.labels - 1)
    }

    fn bind(&mut self, label: Label) {
        let _ = writeln!(self.out, "{}:", self.name_of(label));
    }

    fn patch_frame(&mut self, token: u32, size: u32) {
        assert!(size < 1 << 24, "an arm64 frame is at most 16 MiB");
        let start = self.patches[token as usize];
        let (hi, lo) = ((size >> 12).to_string(), (size & 0xfff).to_string());
        let before = self.out.len();
        let at = start + self.out[start..].find(HIGH).expect("placeholder");

        self.out.replace_range(at..at + HIGH.len(), &hi);
        let at = start + self.out[start..].find(LOW).expect("placeholder");

        self.out.replace_range(at..at + LOW.len(), &lo);
        let delta = self.out.len() as isize - before as isize;

        for later in &mut self.patches[token as usize + 1..] {
            *later = (*later as isize + delta) as usize;
        }
    }

    fn resolve(&mut self) -> Result<(), AsmError> {
        Ok(())
    }

    fn clear(&mut self) {
        self.out.clear();
        self.count = 0;
        self.patches.clear();
    }

    fn product(&self) -> Product<'_> {
        Product::Text(&self.out)
    }
}

impl Emit for Text<'_> {
    fn mov_rr(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "mov\t{}, {}",
            reg(size, dst, true),
            reg(size, src, true)
        ));
    }

    fn mov_imm(&mut self, size: Size, dst: Gpr, imm: u64) {
        let d = reg(size, dst, false);

        for piece in super::mov_sequence(size, imm) {
            let name = match piece.op {
                super::MovOp::Z => "movz",
                super::MovOp::N => "movn",
                super::MovOp::K => "movk",
            };

            self.line(format_args!(
                "{name}\t{d}, #{}, lsl #{}",
                piece.imm16, piece.shift
            ));
        }
    }

    fn load(&mut self, width: Width, dst: Gpr, mem: &Mem) {
        let m = self.mem(width, *mem);

        self.line(format_args!(
            "ldr{}\t{}, {m}",
            sub(width),
            reg(size_of(width), dst, false)
        ));
    }

    fn load_signed(&mut self, width: Width, to: Size, dst: Gpr, mem: &Mem) {
        let m = self.mem(width, *mem);
        let name = match width {
            Width::B1 => "ldrsb",
            Width::B2 => "ldrsh",
            _ => "ldrsw",
        };

        self.line(format_args!("{name}\t{}, {m}", reg(to, dst, false)));
    }

    fn store(&mut self, width: Width, src: Gpr, mem: &Mem) {
        let m = self.mem(width, *mem);

        self.line(format_args!(
            "str{}\t{}, {m}",
            sub(width),
            reg(size_of(width), src, false)
        ));
    }

    fn ldp(&mut self, size: Size, a: Gpr, b: Gpr, mem: &Mem) {
        let w = if size == Size::X {
            Width::B8
        } else {
            Width::B4
        };
        let m = self.mem(w, *mem);

        self.line(format_args!(
            "ldp\t{}, {}, {m}",
            reg(size, a, false),
            reg(size, b, false)
        ));
    }

    fn stp(&mut self, size: Size, a: Gpr, b: Gpr, mem: &Mem) {
        let w = if size == Size::X {
            Width::B8
        } else {
            Width::B4
        };
        let m = self.mem(w, *mem);

        self.line(format_args!(
            "stp\t{}, {}, {m}",
            reg(size, a, false),
            reg(size, b, false)
        ));
    }

    fn fload(&mut self, width: Width, dst: Fpr, mem: &Mem) {
        let m = self.mem(width, *mem);

        self.line(format_args!("ldr\t{}, {m}", fwidth(width, dst)));
    }

    fn fstore(&mut self, width: Width, src: Fpr, mem: &Mem) {
        let m = self.mem(width, *mem);

        self.line(format_args!("str\t{}, {m}", fwidth(width, src)));
    }

    fn add_sub_rr(&mut self, op: AddSub, flags: bool, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        let name = addsub(op, flags);

        self.line(format_args!(
            "{name}\t{}, {}, {}",
            reg(size, dst, !flags),
            reg(size, a, true),
            reg(size, b, false)
        ));
    }

    fn add_sub_rr_lsl(
        &mut self,
        op: AddSub,
        flags: bool,
        size: Size,
        dst: Gpr,
        a: Gpr,
        b: Gpr,
        shift: u8,
    ) {
        let name = addsub(op, flags);

        self.line(format_args!(
            "{name}\t{}, {}, {}, lsl #{shift}",
            reg(size, dst, false),
            reg(size, a, false),
            reg(size, b, false)
        ));
    }

    fn add_sub_ri(
        &mut self,
        op: AddSub,
        flags: bool,
        size: Size,
        dst: Gpr,
        a: Gpr,
        imm: u16,
        shifted: bool,
    ) {
        let name = addsub(op, flags);
        let lsl = if shifted {
            ", lsl #12"
        } else {
            ""
        };

        self.line(format_args!(
            "{name}\t{}, {}, #{imm}{lsl}",
            reg(size, dst, !flags),
            reg(size, a, true)
        ));
    }

    fn logic_rr(&mut self, op: Logic, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.line(format_args!(
            "{}\t{}, {}, {}",
            logic_name(op),
            reg(size, dst, false),
            reg(size, a, false),
            reg(size, b, false)
        ));
    }

    fn logic_ri(&mut self, op: Logic, size: Size, dst: Gpr, a: Gpr, imm: u64) {
        debug_assert!(matches!(
            op,
            Logic::And | Logic::Orr | Logic::Eor | Logic::Ands
        ));
        debug_assert!(super::logical_imm_ok(size, imm));
        // Only `and` and `orr` and `eor` take the stack pointer as destination.
        let sp = op != Logic::Ands;

        self.line(format_args!(
            "{}\t{}, {}, #{imm:#x}",
            logic_name(op),
            reg(size, dst, sp),
            reg(size, a, false)
        ));
    }

    fn madd(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, acc: Gpr) {
        self.line(format_args!(
            "madd\t{}, {}, {}, {}",
            reg(size, dst, false),
            reg(size, a, false),
            reg(size, b, false),
            reg(size, acc, false)
        ));
    }

    fn msub(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, acc: Gpr) {
        self.line(format_args!(
            "msub\t{}, {}, {}, {}",
            reg(size, dst, false),
            reg(size, a, false),
            reg(size, b, false),
            reg(size, acc, false)
        ));
    }

    fn sdiv(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.line(format_args!(
            "sdiv\t{}, {}, {}",
            reg(size, dst, false),
            reg(size, a, false),
            reg(size, b, false)
        ));
    }

    fn udiv(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.line(format_args!(
            "udiv\t{}, {}, {}",
            reg(size, dst, false),
            reg(size, a, false),
            reg(size, b, false)
        ));
    }

    fn umulh(&mut self, dst: Gpr, a: Gpr, b: Gpr) {
        self.line(format_args!(
            "umulh\t{}, {}, {}",
            reg(Size::X, dst, false),
            reg(Size::X, a, false),
            reg(Size::X, b, false)
        ));
    }

    fn smulh(&mut self, dst: Gpr, a: Gpr, b: Gpr) {
        self.line(format_args!(
            "smulh\t{}, {}, {}",
            reg(Size::X, dst, false),
            reg(Size::X, a, false),
            reg(Size::X, b, false)
        ));
    }

    fn shift_rr(&mut self, op: ShiftOp, size: Size, dst: Gpr, a: Gpr, b: Gpr) {
        self.line(format_args!(
            "{}\t{}, {}, {}",
            shift_name(op),
            reg(size, dst, false),
            reg(size, a, false),
            reg(size, b, false)
        ));
    }

    fn shift_ri(&mut self, op: ShiftOp, size: Size, dst: Gpr, a: Gpr, amount: u8) {
        self.line(format_args!(
            "{}\t{}, {}, #{amount}",
            shift_name(op),
            reg(size, dst, false),
            reg(size, a, false)
        ));
    }

    fn ubfm(&mut self, size: Size, dst: Gpr, src: Gpr, immr: u8, imms: u8) {
        self.line(format_args!(
            "ubfm\t{}, {}, #{immr}, #{imms}",
            reg(size, dst, false),
            reg(size, src, false)
        ));
    }

    fn sbfm(&mut self, size: Size, dst: Gpr, src: Gpr, immr: u8, imms: u8) {
        self.line(format_args!(
            "sbfm\t{}, {}, #{immr}, #{imms}",
            reg(size, dst, false),
            reg(size, src, false)
        ));
    }

    fn extr(&mut self, size: Size, dst: Gpr, a: Gpr, b: Gpr, lsb: u8) {
        self.line(format_args!(
            "extr\t{}, {}, {}, #{lsb}",
            reg(size, dst, false),
            reg(size, a, false),
            reg(size, b, false)
        ));
    }

    fn clz(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "clz\t{}, {}",
            reg(size, dst, false),
            reg(size, src, false)
        ));
    }

    fn rbit(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "rbit\t{}, {}",
            reg(size, dst, false),
            reg(size, src, false)
        ));
    }

    fn rev(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "rev\t{}, {}",
            reg(size, dst, false),
            reg(size, src, false)
        ));
    }

    fn rev16(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "rev16\t{}, {}",
            reg(size, dst, false),
            reg(size, src, false)
        ));
    }

    fn csel(&mut self, size: Size, cond: Cond, dst: Gpr, a: Gpr, b: Gpr) {
        self.line(format_args!(
            "csel\t{}, {}, {}, {}",
            reg(size, dst, false),
            reg(size, a, false),
            reg(size, b, false),
            CONDS[cond as usize]
        ));
    }

    fn cset(&mut self, size: Size, cond: Cond, dst: Gpr) {
        self.line(format_args!(
            "cset\t{}, {}",
            reg(size, dst, false),
            CONDS[cond as usize]
        ));
    }

    fn b(&mut self, to: Label) {
        let l = self.name_of(to);

        self.line(format_args!("b\t{l}"));
    }

    fn b_cond(&mut self, cond: Cond, to: Label) {
        let l = self.name_of(to);

        self.line(format_args!("b.{}\t{l}", CONDS[cond as usize]));
    }

    fn adr(&mut self, dst: Gpr, to: Label) {
        let l = self.name_of(to);

        self.line(format_args!("adr\t{}, {l}", reg(Size::X, dst, false)));
    }

    fn cbz(&mut self, size: Size, r: Gpr, to: Label) {
        let l = self.name_of(to);

        self.line(format_args!("cbz\t{}, {l}", reg(size, r, false)));
    }

    fn cbnz(&mut self, size: Size, r: Gpr, to: Label) {
        let l = self.name_of(to);

        self.line(format_args!("cbnz\t{}, {l}", reg(size, r, false)));
    }

    fn tbz(&mut self, r: Gpr, bit: u8, to: Label) {
        let l = self.name_of(to);
        let size = if bit >= 32 {
            Size::X
        } else {
            Size::W
        };

        self.line(format_args!("tbz\t{}, #{bit}, {l}", reg(size, r, false)));
    }

    fn tbnz(&mut self, r: Gpr, bit: u8, to: Label) {
        let l = self.name_of(to);
        let size = if bit >= 32 {
            Size::X
        } else {
            Size::W
        };

        self.line(format_args!("tbnz\t{}, #{bit}, {l}", reg(size, r, false)));
    }

    fn br(&mut self, r: Gpr) {
        self.line(format_args!("br\t{}", reg(Size::X, r, false)));
    }

    fn blr(&mut self, r: Gpr) {
        self.line(format_args!("blr\t{}", reg(Size::X, r, false)));
    }

    fn bl_sym(&mut self, sym: SymId) {
        let n = self.sym(sym);

        self.line(format_args!("bl\t{n}"));
    }

    fn ret(&mut self) {
        self.line(format_args!("ret"));
    }

    fn adrp_add_sym(&mut self, dst: Gpr, sym: SymId, addend: i32) {
        let n = self.sym(sym);
        let plus = if addend == 0 {
            String::new()
        } else {
            format!("{addend:+}")
        };
        let d = reg(Size::X, dst, false);

        if self.mach_o {
            self.line(format_args!("adrp\t{d}, {n}@PAGE{plus}"));
            self.line(format_args!("add\t{d}, {d}, {n}@PAGEOFF{plus}"));
        } else {
            self.line(format_args!("adrp\t{d}, {n}{plus}"));
            self.line(format_args!("add\t{d}, {d}, :lo12:{n}{plus}"));
        }
    }

    fn adrp_ldr_got(&mut self, dst: Gpr, sym: SymId) {
        let n = self.sym(sym);
        let d = reg(Size::X, dst, false);

        if self.mach_o {
            self.line(format_args!("adrp\t{d}, {n}@GOTPAGE"));
            self.line(format_args!("ldr\t{d}, [{d}, {n}@GOTPAGEOFF]"));
        } else {
            self.line(format_args!("adrp\t{d}, :got:{n}"));
            self.line(format_args!("ldr\t{d}, [{d}, :got_lo12:{n}]"));
        }
    }

    fn sub_sp_patchable(&mut self) -> u32 {
        self.patches.push(self.out.len());
        self.line(format_args!("sub\tsp, sp, #{HIGH}, lsl #12"));
        self.line(format_args!("sub\tsp, sp, #{LOW}"));
        self.patches.len() as u32 - 1
    }

    fn fmov_rr(&mut self, p: Prec, dst: Fpr, src: Fpr) {
        self.line(format_args!("fmov\t{}, {}", fr(p, dst), fr(p, src)));
    }

    fn fmov_to_gpr(&mut self, p: Prec, dst: Gpr, src: Fpr) {
        let size = if p == Prec::F32 {
            Size::W
        } else {
            Size::X
        };

        self.line(format_args!(
            "fmov\t{}, {}",
            reg(size, dst, false),
            fr(p, src)
        ));
    }

    fn fmov_from_gpr(&mut self, p: Prec, dst: Fpr, src: Gpr) {
        let size = if p == Prec::F32 {
            Size::W
        } else {
            Size::X
        };

        self.line(format_args!(
            "fmov\t{}, {}",
            fr(p, dst),
            reg(size, src, false)
        ));
    }

    fn farith(&mut self, op: FArith, p: Prec, dst: Fpr, a: Fpr, b: Fpr) {
        let name = match op {
            FArith::Add => "fadd",
            FArith::Sub => "fsub",
            FArith::Mul => "fmul",
            FArith::Div => "fdiv",
            FArith::Max => "fmax",
            FArith::Min => "fmin",
        };

        self.line(format_args!(
            "{name}\t{}, {}, {}",
            fr(p, dst),
            fr(p, a),
            fr(p, b)
        ));
    }

    fn fsqrt(&mut self, p: Prec, dst: Fpr, src: Fpr) {
        self.line(format_args!("fsqrt\t{}, {}", fr(p, dst), fr(p, src)));
    }

    fn fneg(&mut self, p: Prec, dst: Fpr, src: Fpr) {
        self.line(format_args!("fneg\t{}, {}", fr(p, dst), fr(p, src)));
    }

    fn fabs(&mut self, p: Prec, dst: Fpr, src: Fpr) {
        self.line(format_args!("fabs\t{}, {}", fr(p, dst), fr(p, src)));
    }

    fn frint(&mut self, mode: Rint, p: Prec, dst: Fpr, src: Fpr) {
        let m = match mode {
            Rint::N => "n",
            Rint::M => "m",
            Rint::P => "p",
            Rint::Z => "z",
            Rint::A => "a",
            Rint::X => "x",
            Rint::I => "i",
        };

        self.line(format_args!("frint{m}\t{}, {}", fr(p, dst), fr(p, src)));
    }

    fn fcmp(&mut self, p: Prec, a: Fpr, b: Fpr) {
        self.line(format_args!("fcmp\t{}, {}", fr(p, a), fr(p, b)));
    }

    fn fmadd(&mut self, p: Prec, dst: Fpr, a: Fpr, b: Fpr, c: Fpr) {
        self.line(format_args!(
            "fmadd\t{}, {}, {}, {}",
            fr(p, dst),
            fr(p, a),
            fr(p, b),
            fr(p, c)
        ));
    }

    fn fcsel(&mut self, p: Prec, cond: Cond, dst: Fpr, a: Fpr, b: Fpr) {
        self.line(format_args!(
            "fcsel\t{}, {}, {}, {}",
            fr(p, dst),
            fr(p, a),
            fr(p, b),
            CONDS[cond as usize]
        ));
    }

    fn fcvt(&mut self, from: Prec, dst: Fpr, src: Fpr) {
        let to = if from == Prec::F32 {
            Prec::F64
        } else {
            Prec::F32
        };

        self.line(format_args!("fcvt\t{}, {}", fr(to, dst), fr(from, src)));
    }

    fn scvtf(&mut self, size: Size, p: Prec, dst: Fpr, src: Gpr) {
        self.line(format_args!(
            "scvtf\t{}, {}",
            fr(p, dst),
            reg(size, src, false)
        ));
    }

    fn ucvtf(&mut self, size: Size, p: Prec, dst: Fpr, src: Gpr) {
        self.line(format_args!(
            "ucvtf\t{}, {}",
            fr(p, dst),
            reg(size, src, false)
        ));
    }

    fn fcvtzs(&mut self, p: Prec, size: Size, dst: Gpr, src: Fpr) {
        self.line(format_args!(
            "fcvtzs\t{}, {}",
            reg(size, dst, false),
            fr(p, src)
        ));
    }

    fn fcvtzu(&mut self, p: Prec, size: Size, dst: Gpr, src: Fpr) {
        self.line(format_args!(
            "fcvtzu\t{}, {}",
            reg(size, dst, false),
            fr(p, src)
        ));
    }

    fn ldxr(&mut self, width: Width, dst: Gpr, base: Gpr) {
        self.line(format_args!(
            "ldxr{}\t{}, [{}]",
            sub(width),
            reg(size_of(width), dst, false),
            reg(Size::X, base, true)
        ));
    }

    fn stxr(&mut self, width: Width, status: Gpr, src: Gpr, base: Gpr) {
        self.line(format_args!(
            "stxr{}\t{}, {}, [{}]",
            sub(width),
            reg(Size::W, status, false),
            reg(size_of(width), src, false),
            reg(Size::X, base, true)
        ));
    }

    fn ldaxr(&mut self, width: Width, dst: Gpr, base: Gpr) {
        self.line(format_args!(
            "ldaxr{}\t{}, [{}]",
            sub(width),
            reg(size_of(width), dst, false),
            reg(Size::X, base, true)
        ));
    }

    fn stlxr(&mut self, width: Width, status: Gpr, src: Gpr, base: Gpr) {
        self.line(format_args!(
            "stlxr{}\t{}, {}, [{}]",
            sub(width),
            reg(Size::W, status, false),
            reg(size_of(width), src, false),
            reg(Size::X, base, true)
        ));
    }

    fn ldar(&mut self, width: Width, dst: Gpr, base: Gpr) {
        self.line(format_args!(
            "ldar{}\t{}, [{}]",
            sub(width),
            reg(size_of(width), dst, false),
            reg(Size::X, base, true)
        ));
    }

    fn stlr(&mut self, width: Width, src: Gpr, base: Gpr) {
        self.line(format_args!(
            "stlr{}\t{}, [{}]",
            sub(width),
            reg(size_of(width), src, false),
            reg(Size::X, base, true)
        ));
    }

    fn dmb(&mut self, kind: Barrier) {
        let o = match kind {
            Barrier::Ish => "ish",
            Barrier::IshLd => "ishld",
            Barrier::IshSt => "ishst",
        };

        self.line(format_args!("dmb\t{o}"));
    }

    fn yield_(&mut self) {
        self.line(format_args!("yield"));
    }

    fn isb(&mut self) {
        self.line(format_args!("isb"));
    }

    fn mrs_cntvct(&mut self, dst: Gpr) {
        self.line(format_args!(
            "mrs\t{}, cntvct_el0",
            reg(Size::X, dst, false)
        ));
    }

    fn verbatim(&mut self, words: &[u32]) {
        for word in words {
            self.line(format_args!(".inst\t{word:#010x}"));
        }
    }

    fn brk(&mut self, imm: u16) {
        self.line(format_args!("brk\t#{imm}"));
    }

    fn nop(&mut self) {
        self.line(format_args!("nop"));
    }

    fn cnt_8b(&mut self, dst: Fpr, src: Fpr) {
        self.line(format_args!("cnt\tv{}.8b, v{}.8b", dst.0, src.0));
    }

    fn addv_8b(&mut self, dst: Fpr, src: Fpr) {
        self.line(format_args!("addv\tb{}, v{}.8b", dst.0, src.0));
    }

    fn neon(&mut self, op: Neon, lane: u8, dst: Fpr, a: Fpr, b: Fpr) {
        let (name, shape) = (op.name(), op.arrangement(lane));

        self.line(format_args!(
            "{name}\tv{}.{shape}, v{}.{shape}, v{}.{shape}",
            dst.0, a.0, b.0
        ));
    }

    fn neon_not(&mut self, dst: Fpr, src: Fpr) {
        self.line(format_args!("mvn\tv{}.16b, v{}.16b", dst.0, src.0));
    }

    fn neon_dup(&mut self, lane: u8, dst: Fpr, src: Gpr) {
        let size = if lane == 8 {
            Size::X
        } else {
            Size::W
        };
        let (shape, src) = (neon::arrangement(lane), reg(size, src, false));

        self.line(format_args!("dup\tv{}.{shape}, {src}", dst.0));
    }

    fn neon_dup_lane(&mut self, lane: u8, dst: Fpr, src: Fpr) {
        let (shape, element) = (neon::arrangement(lane), neon::element(lane));

        self.line(format_args!(
            "dup\tv{}.{shape}, v{}.{element}[0]",
            dst.0, src.0
        ));
    }

    fn neon_umov_d(&mut self, dst: Gpr, src: Fpr, index: u8) {
        let dst = reg(Size::X, dst, false);

        self.line(format_args!("mov\t{dst}, v{}.d[{index}]", src.0));
    }

    fn neon_ins_d(&mut self, dst: Fpr, index: u8, src: Gpr) {
        let src = reg(Size::X, src, false);

        self.line(format_args!("mov\tv{}.d[{index}], {src}", dst.0));
    }

    fn neon_tbl(&mut self, dst: Fpr, table: Fpr, indices: Fpr) {
        self.line(format_args!(
            "tbl\tv{}.16b, {{v{}.16b}}, v{}.16b",
            dst.0, table.0, indices.0
        ));
    }

    fn neon_sign_bytes(&mut self, dst: Fpr, src: Fpr) {
        self.line(format_args!("sshr\tv{}.16b, v{}.16b, #7", dst.0, src.0));
    }
}

fn addsub(op: AddSub, flags: bool) -> &'static str {
    match (op, flags) {
        (AddSub::Add, false) => "add",
        (AddSub::Add, true) => "adds",
        (AddSub::Sub, false) => "sub",
        (AddSub::Sub, true) => "subs",
    }
}

fn logic_name(op: Logic) -> &'static str {
    match op {
        Logic::And => "and",
        Logic::Orr => "orr",
        Logic::Eor => "eor",
        Logic::Ands => "ands",
        Logic::Bic => "bic",
        Logic::Orn => "orn",
        Logic::Eon => "eon",
        Logic::Bics => "bics",
    }
}

fn shift_name(op: ShiftOp) -> &'static str {
    match op {
        ShiftOp::Lsl => "lsl",
        ShiftOp::Lsr => "lsr",
        ShiftOp::Asr => "asr",
        ShiftOp::Ror => "ror",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(f: impl FnOnce(&mut Text<'_>)) -> String {
        let names = |s: SymId, out: &mut String| {
            let _ = write!(out, "sym{}", s.0);
        };
        let mut t = Text::new(&names, 1);

        f(&mut t);
        let Product::Text(s) = t.product() else {
            unreachable!()
        };

        s.to_string()
    }

    #[test]
    fn registers_and_memory_forms() {
        let s = text(|t| {
            t.load(Width::B1, Gpr(0), &Mem::offset(Gpr::SP, 8));
            t.store(
                Width::B8,
                Gpr::ZR,
                &Mem::Pre {
                    base: Gpr::SP,
                    disp: -16,
                },
            );
            t.load(
                Width::B4,
                Gpr(1),
                &Mem::Indexed {
                    base: Gpr(2),
                    index: Gpr(3),
                    extend: Extend::Lsl,
                    scaled: true,
                },
            );
            t.add_sub_ri(AddSub::Sub, true, Size::X, Gpr::ZR, Gpr(4), 5, false);
        });

        assert_eq!(
            s,
            "\tldrb\tw0, [sp, #8]\n\tstr\txzr, [sp, #-16]!\n\tldr\tw1, [x2, x3, lsl #2]\n\tsubs\txzr, x4, #5\n"
        );
    }

    #[test]
    fn the_frame_size_patch_fills_both_instructions() {
        let names = |_: SymId, _: &mut String| {};
        let mut t = Text::new(&names, 0);
        let token = t.sub_sp_patchable();

        t.patch_frame(token, 0x12_345);
        let Product::Text(s) = t.product() else {
            unreachable!()
        };

        assert_eq!(s, "\tsub\tsp, sp, #18, lsl #12\n\tsub\tsp, sp, #837\n");
    }
}
