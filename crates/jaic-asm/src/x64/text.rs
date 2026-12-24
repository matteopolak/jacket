//! The assembly printer: AT&T syntax for GNU `as`.
use std::fmt::Write;

use jaic_object::{RelocKind, SymId};

use super::{
    Alu, Base, Cond, Emit, ExtOp, FArith, Fence, Gpr, Mem, Packed, PackedImm, PackedShift,
    Prefetch, Shift, Size, Xmm,
};
use crate::{AsmError, Code, Label, Prec, Product};

const R64: [&str; 16] = [
    "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13",
    "r14", "r15",
];

const R32: [&str; 16] = [
    "eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d", "r11d", "r12d",
    "r13d", "r14d", "r15d",
];

const R16: [&str; 16] = [
    "ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8w", "r9w", "r10w", "r11w", "r12w", "r13w",
    "r14w", "r15w",
];

const R8: [&str; 16] = [
    "al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b", "r12b",
    "r13b", "r14b", "r15b",
];

const CONDS: [&str; 16] = [
    "o", "no", "b", "ae", "e", "ne", "be", "a", "s", "ns", "p", "np", "l", "ge", "le", "g",
];

/// The register name (with `%`) of `r` at `size`.
fn reg(size: Size, r: Gpr) -> String {
    let i = (r.0 & 15) as usize;
    let name = match size {
        Size::B1 => R8[i],
        Size::B2 => R16[i],
        Size::B4 => R32[i],
        Size::B8 => R64[i],
    };

    format!("%{name}")
}

fn suffix(size: Size) -> char {
    match size {
        Size::B1 => 'b',
        Size::B2 => 'w',
        Size::B4 => 'l',
        Size::B8 => 'q',
    }
}

fn alu_name(op: Alu) -> &'static str {
    ["add", "or", "adc", "sbb", "and", "sub", "xor", "cmp"][op as usize]
}

fn shift_name(op: Shift) -> &'static str {
    match op {
        Shift::Rol => "rol",
        Shift::Ror => "ror",
        Shift::Shl => "shl",
        Shift::Shr => "shr",
        Shift::Sar => "sar",
    }
}

fn ps(p: Prec) -> &'static str {
    match p {
        Prec::F32 => "ss",
        Prec::F64 => "sd",
    }
}

/// Prints x86-64 as AT&T assembly. Labels are `.L<unit>_<n>`, so the text of functions made by
/// different units can share one file.
pub struct Text<'a> {
    names: &'a dyn Fn(SymId, &mut String),
    unit: u32,
    out: String,
    labels: u32,
    count: u32,
    /// Where the frame-size placeholders are: (byte offset, length).
    patches: Vec<(usize, usize)>,
    /// Whether an `X64Plt32` call is spelled `name@PLT`: ELF only (see [`Text::plt`]).
    plt: bool,
}

/// Where the frame size goes until it is known.
const PLACEHOLDER: &str = "$@FRAME@@";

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
            plt: true,
        }
    }

    /// Whether a call to a procedure (`X64Plt32`) is spelled `call name@PLT`, as ELF writes it
    /// (the default), or `call name` for Mach-O and COFF, whose assemblers make the branch
    /// relocation (`X86_64_RELOC_BRANCH`, `IMAGE_REL_AMD64_REL32`) from the plain call.
    #[must_use]
    pub fn plt(mut self, plt: bool) -> Self {
        self.plt = plt;
        self
    }

    fn sym(&self, sym: SymId) -> String {
        let mut name = String::new();

        (self.names)(sym, &mut name);
        name
    }

    fn mem(&self, m: &Mem) -> String {
        let mut s = String::new();

        match m.base {
            Base::Rip(sym) => {
                s.push_str(&self.sym(sym));

                if m.disp != 0 {
                    let _ = write!(s, "{:+}", m.disp);
                }

                s.push_str("(%rip)");
            }
            Base::Reg(b) => {
                if m.disp != 0 {
                    let _ = write!(s, "{}", m.disp);
                }

                let _ = write!(s, "({}", reg(Size::B8, b));

                if let Some((i, scale)) = m.index {
                    let _ = write!(s, ",{},{}", reg(Size::B8, i), scale.factor());
                }

                s.push(')');
            }
        }

        s
    }

    fn line(&mut self, text: std::fmt::Arguments<'_>) {
        self.out.push('\t');
        let _ = self.out.write_fmt(text);

        self.out.push('\n');
        self.count += 1;
    }

    fn name_of(label: Label, unit: u32) -> String {
        format!(".L{unit}_{}", label.index())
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
        let _ = writeln!(self.out, "{}:", Self::name_of(label, self.unit));
    }

    fn patch_frame(&mut self, token: u32, size: u32) {
        let (at, len) = self.patches[token as usize];
        let digits = format!("${size}");

        self.out.replace_range(at..at + len, &digits);
        self.patches[token as usize].1 = digits.len();

        let delta = digits.len() as isize - len as isize;

        for later in &mut self.patches[token as usize + 1..] {
            later.0 = (later.0 as isize + delta) as usize;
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
            "mov{}\t{}, {}",
            suffix(size),
            reg(size, src),
            reg(size, dst)
        ));
    }

    fn mov_ri(&mut self, size: Size, dst: Gpr, imm: i64) {
        if size == Size::B8 && (0..=i64::from(u32::MAX)).contains(&imm) {
            self.line(format_args!("movl\t${imm}, {}", reg(Size::B4, dst)));
        } else if size == Size::B8 && i32::try_from(imm).is_err() {
            self.line(format_args!("movabsq\t${imm}, {}", reg(size, dst)));
        } else {
            self.line(format_args!(
                "mov{}\t${imm}, {}",
                suffix(size),
                reg(size, dst)
            ));
        }
    }

    fn mov_rm(&mut self, size: Size, dst: Gpr, src: &Mem) {
        let m = self.mem(src);

        self.line(format_args!("mov{}\t{m}, {}", suffix(size), reg(size, dst)));
    }

    fn mov_mr(&mut self, size: Size, dst: &Mem, src: Gpr) {
        let m = self.mem(dst);

        self.line(format_args!("mov{}\t{}, {m}", suffix(size), reg(size, src)));
    }

    fn mov_mi(&mut self, size: Size, dst: &Mem, imm: i32) {
        let m = self.mem(dst);

        self.line(format_args!("mov{}\t${imm}, {m}", suffix(size)));
    }

    fn movzx_rr(&mut self, from: Size, dst: Gpr, src: Gpr) {
        match from {
            Size::B1 => self.line(format_args!(
                "movzbl\t{}, {}",
                reg(from, src),
                reg(Size::B4, dst)
            )),
            Size::B2 => self.line(format_args!(
                "movzwl\t{}, {}",
                reg(from, src),
                reg(Size::B4, dst)
            )),
            _ => self.line(format_args!(
                "movl\t{}, {}",
                reg(Size::B4, src),
                reg(Size::B4, dst)
            )),
        }
    }

    fn movzx_rm(&mut self, from: Size, dst: Gpr, src: &Mem) {
        let m = self.mem(src);

        match from {
            Size::B1 => self.line(format_args!("movzbl\t{m}, {}", reg(Size::B4, dst))),
            Size::B2 => self.line(format_args!("movzwl\t{m}, {}", reg(Size::B4, dst))),
            _ => self.line(format_args!("movl\t{m}, {}", reg(Size::B4, dst))),
        }
    }

    fn movsx_rr(&mut self, from: Size, to: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "movs{}{}\t{}, {}",
            suffix(from),
            suffix(to),
            reg(from, src),
            reg(to, dst)
        ));
    }

    fn movsx_rm(&mut self, from: Size, to: Size, dst: Gpr, src: &Mem) {
        let m = self.mem(src);

        self.line(format_args!(
            "movs{}{}\t{m}, {}",
            suffix(from),
            suffix(to),
            reg(to, dst)
        ));
    }

    fn lea(&mut self, dst: Gpr, src: &Mem) {
        let m = self.mem(src);

        self.line(format_args!("leaq\t{m}, {}", reg(Size::B8, dst)));
    }

    fn alu_rr(&mut self, op: Alu, size: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "{}{}\t{}, {}",
            alu_name(op),
            suffix(size),
            reg(size, src),
            reg(size, dst)
        ));
    }

    fn alu_ri(&mut self, op: Alu, size: Size, dst: Gpr, imm: i32) {
        self.line(format_args!(
            "{}{}\t${imm}, {}",
            alu_name(op),
            suffix(size),
            reg(size, dst)
        ));
    }

    fn alu_rm(&mut self, op: Alu, size: Size, dst: Gpr, src: &Mem) {
        let m = self.mem(src);

        self.line(format_args!(
            "{}{}\t{m}, {}",
            alu_name(op),
            suffix(size),
            reg(size, dst)
        ));
    }

    fn alu_mr(&mut self, op: Alu, size: Size, dst: &Mem, src: Gpr) {
        let m = self.mem(dst);

        self.line(format_args!(
            "{}{}\t{}, {m}",
            alu_name(op),
            suffix(size),
            reg(size, src)
        ));
    }

    fn alu_mi(&mut self, op: Alu, size: Size, dst: &Mem, imm: i32) {
        let m = self.mem(dst);

        self.line(format_args!(
            "{}{}\t${imm}, {m}",
            alu_name(op),
            suffix(size)
        ));
    }

    fn test_rr(&mut self, size: Size, a: Gpr, b: Gpr) {
        self.line(format_args!(
            "test{}\t{}, {}",
            suffix(size),
            reg(size, b),
            reg(size, a)
        ));
    }

    fn test_ri(&mut self, size: Size, a: Gpr, imm: i32) {
        self.line(format_args!(
            "test{}\t${imm}, {}",
            suffix(size),
            reg(size, a)
        ));
    }

    fn imul_rr(&mut self, size: Size, dst: Gpr, src: Gpr) {
        debug_assert_ne!(size, Size::B1);
        self.line(format_args!(
            "imul{}\t{}, {}",
            suffix(size),
            reg(size, src),
            reg(size, dst)
        ));
    }

    fn imul_rri(&mut self, size: Size, dst: Gpr, src: Gpr, imm: i32) {
        debug_assert_ne!(size, Size::B1);
        self.line(format_args!(
            "imul{}\t${imm}, {}, {}",
            suffix(size),
            reg(size, src),
            reg(size, dst)
        ));
    }

    fn mul_r(&mut self, size: Size, src: Gpr) {
        self.line(format_args!("mul{}\t{}", suffix(size), reg(size, src)));
    }

    fn imul_r(&mut self, size: Size, src: Gpr) {
        self.line(format_args!("imul{}\t{}", suffix(size), reg(size, src)));
    }

    fn div_r(&mut self, size: Size, src: Gpr) {
        self.line(format_args!("div{}\t{}", suffix(size), reg(size, src)));
    }

    fn idiv_r(&mut self, size: Size, src: Gpr) {
        self.line(format_args!("idiv{}\t{}", suffix(size), reg(size, src)));
    }

    fn sign_extend_acc(&mut self, size: Size) {
        let name = match size {
            Size::B1 => "cbtw",
            Size::B2 => "cwtd",
            Size::B4 => "cltd",
            Size::B8 => "cqto",
        };

        self.line(format_args!("{name}"));
    }

    fn neg_r(&mut self, size: Size, r: Gpr) {
        self.line(format_args!("neg{}\t{}", suffix(size), reg(size, r)));
    }

    fn not_r(&mut self, size: Size, r: Gpr) {
        self.line(format_args!("not{}\t{}", suffix(size), reg(size, r)));
    }

    fn shift_ri(&mut self, op: Shift, size: Size, r: Gpr, count: u8) {
        self.line(format_args!(
            "{}{}\t${count}, {}",
            shift_name(op),
            suffix(size),
            reg(size, r)
        ));
    }

    fn shift_cl(&mut self, op: Shift, size: Size, r: Gpr) {
        self.line(format_args!(
            "{}{}\t%cl, {}",
            shift_name(op),
            suffix(size),
            reg(size, r)
        ));
    }

    fn bswap(&mut self, size: Size, r: Gpr) {
        debug_assert!(matches!(size, Size::B4 | Size::B8));
        self.line(format_args!("bswap\t{}", reg(size, r)));
    }

    fn bsf(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "bsf{}\t{}, {}",
            suffix(size),
            reg(size, src),
            reg(size, dst)
        ));
    }

    fn bsr(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "bsr{}\t{}, {}",
            suffix(size),
            reg(size, src),
            reg(size, dst)
        ));
    }

    fn setcc(&mut self, cond: Cond, dst: Gpr) {
        self.line(format_args!(
            "set{}\t{}",
            CONDS[cond as usize],
            reg(Size::B1, dst)
        ));
    }

    fn cmovcc(&mut self, cond: Cond, size: Size, dst: Gpr, src: Gpr) {
        self.line(format_args!(
            "cmov{}{}\t{}, {}",
            CONDS[cond as usize],
            suffix(size),
            reg(size, src),
            reg(size, dst)
        ));
    }

    fn jmp(&mut self, to: Label) {
        self.line(format_args!("jmp\t{}", Self::name_of(to, self.unit)));
    }

    fn jcc(&mut self, cond: Cond, to: Label) {
        self.line(format_args!(
            "j{}\t{}",
            CONDS[cond as usize],
            Self::name_of(to, self.unit)
        ));
    }

    fn jmp_r(&mut self, r: Gpr) {
        self.line(format_args!("jmp\t*{}", reg(Size::B8, r)));
    }

    fn jmp_m(&mut self, m: &Mem) {
        let m = self.mem(m);

        self.line(format_args!("jmp\t*{m}"));
    }

    fn call_sym(&mut self, sym: SymId, kind: RelocKind) {
        let name = self.sym(sym);

        debug_assert!(matches!(kind, RelocKind::X64Pc32 | RelocKind::X64Plt32));

        if kind == RelocKind::X64Plt32 && self.plt {
            self.line(format_args!("call\t{name}@PLT"));
        } else {
            self.line(format_args!("call\t{name}"));
        }
    }

    fn call_r(&mut self, r: Gpr) {
        self.line(format_args!("call\t*{}", reg(Size::B8, r)));
    }

    fn call_m(&mut self, m: &Mem) {
        let m = self.mem(m);

        self.line(format_args!("call\t*{m}"));
    }

    fn ret(&mut self) {
        self.line(format_args!("ret"));
    }

    fn push(&mut self, r: Gpr) {
        self.line(format_args!("pushq\t{}", reg(Size::B8, r)));
    }

    fn pop(&mut self, r: Gpr) {
        self.line(format_args!("popq\t{}", reg(Size::B8, r)));
    }

    fn verbatim(&mut self, bytes: &[u8]) {
        for row in bytes.chunks(12) {
            let row: Vec<String> = row.iter().map(|b| format!("0x{b:02x}")).collect();

            self.line(format_args!(".byte\t{}", row.join(", ")));
        }
    }

    fn ud2(&mut self) {
        self.line(format_args!("ud2"));
    }

    fn int3(&mut self) {
        self.line(format_args!("int3"));
    }

    fn nop(&mut self, bytes: u8) {
        self.line(format_args!(".nops\t{bytes}"));
    }

    fn sub_rsp_patchable(&mut self) -> u32 {
        self.out.push_str("\tsubq\t");
        self.patches.push((self.out.len(), PLACEHOLDER.len()));
        self.out.push_str(PLACEHOLDER);
        self.out.push_str(", %rsp\n");
        self.count += 1;
        self.patches.len() as u32 - 1
    }

    fn lea_sym(&mut self, dst: Gpr, sym: SymId, addend: i32) {
        let m = self.mem(&Mem::rip(sym, addend));

        self.line(format_args!("leaq\t{m}, {}", reg(Size::B8, dst)));
    }

    fn mov_got(&mut self, dst: Gpr, sym: SymId) {
        let name = self.sym(sym);

        self.line(format_args!(
            "movq\t{name}@GOTPCREL(%rip), {}",
            reg(Size::B8, dst)
        ));
    }

    fn fmov_rr(&mut self, _p: Prec, dst: Xmm, src: Xmm) {
        self.line(format_args!("movaps\t%xmm{}, %xmm{}", src.0, dst.0));
    }

    fn fmov_rm(&mut self, p: Prec, dst: Xmm, src: &Mem) {
        let m = self.mem(src);

        self.line(format_args!("mov{}\t{m}, %xmm{}", ps(p), dst.0));
    }

    fn fmov_mr(&mut self, p: Prec, dst: &Mem, src: Xmm) {
        let m = self.mem(dst);

        self.line(format_args!("mov{}\t%xmm{}, {m}", ps(p), src.0));
    }

    fn farith(&mut self, op: FArith, p: Prec, dst: Xmm, src: Xmm) {
        let name = match op {
            FArith::Add => "add",
            FArith::Sub => "sub",
            FArith::Mul => "mul",
            FArith::Div => "div",
            FArith::Sqrt => "sqrt",
        };

        self.line(format_args!(
            "{name}{}\t%xmm{}, %xmm{}",
            ps(p),
            src.0,
            dst.0
        ));
    }

    fn fcmp(&mut self, p: Prec, a: Xmm, b: Xmm) {
        let name = if p == Prec::F32 {
            "ucomiss"
        } else {
            "ucomisd"
        };

        self.line(format_args!("{name}\t%xmm{}, %xmm{}", b.0, a.0));
    }

    fn fbits_to_gpr(&mut self, p: Prec, dst: Gpr, src: Xmm) {
        let (size, name) = if p == Prec::F32 {
            (Size::B4, "movd")
        } else {
            (Size::B8, "movq")
        };

        self.line(format_args!("{name}\t%xmm{}, {}", src.0, reg(size, dst)));
    }

    fn fbits_from_gpr(&mut self, p: Prec, dst: Xmm, src: Gpr) {
        let (size, name) = if p == Prec::F32 {
            (Size::B4, "movd")
        } else {
            (Size::B8, "movq")
        };

        self.line(format_args!("{name}\t{}, %xmm{}", reg(size, src), dst.0));
    }

    fn cvt_int_to_f(&mut self, int: Size, p: Prec, dst: Xmm, src: Gpr) {
        self.line(format_args!(
            "cvtsi2{}{}\t{}, %xmm{}",
            ps(p),
            suffix(int),
            reg(int, src),
            dst.0
        ));
    }

    fn cvt_f_to_int_trunc(&mut self, p: Prec, int: Size, dst: Gpr, src: Xmm) {
        self.line(format_args!(
            "cvtt{}2si\t%xmm{}, {}",
            ps(p),
            src.0,
            reg(int, dst)
        ));
    }

    fn cvt_f_to_f(&mut self, from: Prec, dst: Xmm, src: Xmm) {
        let name = if from == Prec::F32 {
            "cvtss2sd"
        } else {
            "cvtsd2ss"
        };

        self.line(format_args!("{name}\t%xmm{}, %xmm{}", src.0, dst.0));
    }

    fn fxor(&mut self, p: Prec, dst: Xmm, src: Xmm) {
        let name = if p == Prec::F32 {
            "xorps"
        } else {
            "xorpd"
        };

        self.line(format_args!("{name}\t%xmm{}, %xmm{}", src.0, dst.0));
    }

    fn fand_m(&mut self, p: Prec, dst: Xmm, mask: &Mem) {
        let m = self.mem(mask);
        let name = if p == Prec::F32 {
            "andps"
        } else {
            "andpd"
        };

        self.line(format_args!("{name}\t{m}, %xmm{}", dst.0));
    }

    fn fxor_m(&mut self, p: Prec, dst: Xmm, mask: &Mem) {
        let m = self.mem(mask);
        let name = if p == Prec::F32 {
            "xorps"
        } else {
            "xorpd"
        };

        self.line(format_args!("{name}\t{m}, %xmm{}", dst.0));
    }

    fn movdqu_rm(&mut self, dst: Xmm, src: &Mem) {
        let m = self.mem(src);

        self.line(format_args!("movdqu\t{m}, %xmm{}", dst.0));
    }

    fn movdqu_mr(&mut self, dst: &Mem, src: Xmm) {
        let m = self.mem(dst);

        self.line(format_args!("movdqu\t%xmm{}, {m}", src.0));
    }

    fn pmovmskb(&mut self, dst: Gpr, src: Xmm) {
        self.line(format_args!(
            "pmovmskb\t%xmm{}, {}",
            src.0,
            reg(Size::B4, dst)
        ));
    }

    fn ypacked(&mut self, op: Packed, dst: Xmm, src: Xmm) {
        if op == Packed::Movdqa {
            self.line(format_args!("vmovdqa\t%ymm{}, %ymm{}", src.0, dst.0));
        } else {
            // Assemblers swap the sources of a float `+` or `*` to reach the two-byte prefix.
            let long = if op.keeps_order() && src.0 >= 8 && dst.0 < 8 {
                "{vex3} "
            } else {
                ""
            };

            self.line(format_args!(
                "{long}v{}\t%ymm{}, %ymm{}, %ymm{}",
                op.name(),
                src.0,
                dst.0,
                dst.0
            ));
        }
    }

    fn ypacked_imm(&mut self, op: PackedImm, dst: Xmm, src: Xmm, imm: u8) {
        match op {
            PackedImm::Pshufd => {
                self.line(format_args!(
                    "vpshufd\t${imm}, %ymm{}, %ymm{}",
                    src.0, dst.0
                ));
            }
            PackedImm::Cmpps | PackedImm::Cmppd => {
                let name = if op == PackedImm::Cmpps {
                    "vcmpps"
                } else {
                    "vcmppd"
                };

                self.line(format_args!(
                    "{name}\t${imm}, %ymm{}, %ymm{}, %ymm{}",
                    src.0, dst.0, dst.0
                ));
            }
        }
    }

    fn ypacked_shift(&mut self, op: PackedShift, dst: Xmm, count: u8) {
        let name = match op {
            PackedShift::Psllw => "vpsllw",
            PackedShift::Psrlw => "vpsrlw",
            PackedShift::Psllq => "vpsllq",
            PackedShift::Psrlq => "vpsrlq",
        };

        self.line(format_args!(
            "{name}\t${count}, %ymm{}, %ymm{}",
            dst.0, dst.0
        ));
    }

    fn ymovdqu_rm(&mut self, dst: Xmm, src: &Mem) {
        let src = self.mem(src);

        self.line(format_args!("vmovdqu\t{src}, %ymm{}", dst.0));
    }

    fn ymovdqu_mr(&mut self, dst: &Mem, src: Xmm) {
        let dst = self.mem(dst);

        self.line(format_args!("vmovdqu\t%ymm{}, {dst}", src.0));
    }

    fn ybroadcast(&mut self, size: Size, dst: Xmm, src: Xmm) {
        let lane = match size {
            Size::B1 => 'b',
            Size::B2 => 'w',
            Size::B4 => 'd',
            Size::B8 => 'q',
        };

        self.line(format_args!(
            "vpbroadcast{lane}\t%xmm{}, %ymm{}",
            src.0, dst.0
        ));
    }

    fn ybroadcast16(&mut self, dst: Xmm, src: &Mem) {
        let src = self.mem(src);

        self.line(format_args!("vbroadcasti128\t{src}, %ymm{}", dst.0));
    }

    fn yshufb(&mut self, dst: Xmm, order: Xmm) {
        self.line(format_args!(
            "vpshufb\t%ymm{}, %ymm{}, %ymm{}",
            order.0, dst.0, dst.0
        ));
    }

    fn ypmovmskb(&mut self, dst: Gpr, src: Xmm) {
        let dst = reg(Size::B4, dst);

        self.line(format_args!("vpmovmskb\t%ymm{}, {dst}", src.0));
    }

    fn vmov_from_gpr(&mut self, size: Size, dst: Xmm, src: Gpr) {
        let name = if size == Size::B8 {
            "vmovq"
        } else {
            "vmovd"
        };
        let src = reg(size, src);

        self.line(format_args!("{name}\t{src}, %xmm{}", dst.0));
    }

    fn vzeroupper(&mut self) {
        self.line(format_args!("vzeroupper"));
    }

    fn packed(&mut self, op: Packed, dst: Xmm, src: Xmm) {
        self.line(format_args!("{}\t%xmm{}, %xmm{}", op.name(), src.0, dst.0));
    }

    fn packed_imm(&mut self, op: PackedImm, dst: Xmm, src: Xmm, imm: u8) {
        let name = match op {
            PackedImm::Pshufd => "pshufd",
            PackedImm::Cmpps => "cmpps",
            PackedImm::Cmppd => "cmppd",
        };

        self.line(format_args!("{name}\t${imm}, %xmm{}, %xmm{}", src.0, dst.0));
    }

    fn packed_shift(&mut self, op: PackedShift, dst: Xmm, count: u8) {
        let name = match op {
            PackedShift::Psllw => "psllw",
            PackedShift::Psrlw => "psrlw",
            PackedShift::Psllq => "psllq",
            PackedShift::Psrlq => "psrlq",
        };

        self.line(format_args!("{name}\t${count}, %xmm{}", dst.0));
    }

    fn lock_cmpxchg(&mut self, size: Size, dst: &Mem, src: Gpr) {
        let m = self.mem(dst);

        self.line(format_args!(
            "lock cmpxchg{}\t{}, {m}",
            suffix(size),
            reg(size, src)
        ));
    }

    fn xchg_mr(&mut self, size: Size, dst: &Mem, src: Gpr) {
        let m = self.mem(dst);

        self.line(format_args!(
            "xchg{}\t{}, {m}",
            suffix(size),
            reg(size, src)
        ));
    }

    fn lock_xadd(&mut self, size: Size, dst: &Mem, src: Gpr) {
        let m = self.mem(dst);

        self.line(format_args!(
            "lock xadd{}\t{}, {m}",
            suffix(size),
            reg(size, src)
        ));
    }

    fn lock_alu_mr(&mut self, op: Alu, size: Size, dst: &Mem, src: Gpr) {
        let m = self.mem(dst);

        self.line(format_args!(
            "lock {}{}\t{}, {m}",
            alu_name(op),
            suffix(size),
            reg(size, src)
        ));
    }

    fn rep_movsb(&mut self) {
        self.line(format_args!("rep movsb"));
    }

    fn rep_stosb(&mut self) {
        self.line(format_args!("rep stosb"));
    }

    fn pause(&mut self) {
        self.line(format_args!("pause"));
    }

    fn fence(&mut self, kind: Fence) {
        let name = match kind {
            Fence::Load => "lfence",
            Fence::Store => "sfence",
            Fence::Full => "mfence",
        };

        self.line(format_args!("{name}"));
    }

    fn prefetch(&mut self, hint: Prefetch, m: &Mem) {
        let m = self.mem(m);
        let name = match hint {
            Prefetch::T0 => "prefetcht0",
            Prefetch::T1 => "prefetcht1",
            Prefetch::T2 => "prefetcht2",
            Prefetch::Nta => "prefetchnta",
        };

        self.line(format_args!("{name}\t{m}"));
    }

    fn cpuid(&mut self) {
        self.line(format_args!("cpuid"));
    }

    fn xgetbv(&mut self) {
        self.line(format_args!("xgetbv"));
    }

    fn rdtsc(&mut self) {
        self.line(format_args!("rdtsc"));
    }

    fn rdtscp(&mut self) {
        self.line(format_args!("rdtscp"));
    }

    fn rdrand(&mut self, size: Size, dst: Gpr) {
        self.line(format_args!("rdrand\t{}", reg(size, dst)));
    }

    fn rdseed(&mut self, size: Size, dst: Gpr) {
        self.line(format_args!("rdseed\t{}", reg(size, dst)));
    }

    fn syscall(&mut self) {
        self.line(format_args!("syscall"));
    }

    fn fld_m80(&mut self, m: &Mem) {
        let m = self.mem(m);

        self.line(format_args!("fldt\t{m}"));
    }

    fn fstp_m80(&mut self, m: &Mem) {
        let m = self.mem(m);

        self.line(format_args!("fstpt\t{m}"));
    }

    fn ext(&mut self, op: ExtOp, size: Size, dst: u8, a: u8, b: u8) {
        use ExtOp as E;

        let r = |n: u8| reg(size, Gpr(n));
        let name = match op {
            E::Popcnt => "popcnt",
            E::Lzcnt => "lzcnt",
            E::Tzcnt => "tzcnt",
            E::Blsr => "blsr",
            E::Blsi => "blsi",
            E::Blsmsk => "blsmsk",
            E::Andn => "andn",
            E::Bextr => "bextr",
            E::Bzhi => "bzhi",
            E::Pdep => "pdep",
            E::Pext => "pext",
            E::Shlx => "shlx",
            E::Shrx => "shrx",
            E::Sarx => "sarx",
            E::Rorx(_) => "rorx",
            E::Mulx => "mulx",
            E::Crc32 => "crc32",
            E::Adcx => "adcx",
            E::Adox => "adox",
            E::MovbeLoad | E::MovbeStore => "movbe",
            E::Aesenc => "aesenc",
            E::Aesenclast => "aesenclast",
            E::Aesdec => "aesdec",
            E::Aesdeclast => "aesdeclast",
            E::Aesimc => "aesimc",
            E::Aeskeygenassist(_) => "aeskeygenassist",
            E::Pclmulqdq(_) => "pclmulqdq",
        };
        let at = |base: u8| self.mem(&Mem::base(Gpr(base), 0));
        let operands = match op {
            E::Popcnt | E::Lzcnt | E::Tzcnt | E::Blsr | E::Blsi | E::Blsmsk => {
                format!("{}, {}", r(a), r(dst))
            }
            E::Andn | E::Pdep | E::Pext | E::Mulx => {
                format!("{}, {}, {}", r(b), r(a), r(dst))
            }
            E::Bextr | E::Bzhi | E::Shlx | E::Shrx | E::Sarx => {
                format!("{}, {}, {}", r(b), r(a), r(dst))
            }
            E::Rorx(n) => format!("${n}, {}, {}", r(a), r(dst)),
            E::Crc32 => {
                let acc = if size == Size::B8 {
                    Size::B8
                } else {
                    Size::B4
                };

                format!("{}, {}", r(a), reg(acc, Gpr(dst)))
            }
            E::Adcx | E::Adox => format!("{}, {}", r(a), r(dst)),
            E::MovbeLoad => format!("{}, {}", at(a), r(dst)),
            E::MovbeStore => format!("{}, {}", r(dst), at(a)),
            E::Aesenc | E::Aesenclast | E::Aesdec | E::Aesdeclast | E::Aesimc => {
                format!("%xmm{a}, %xmm{dst}")
            }
            E::Aeskeygenassist(n) | E::Pclmulqdq(n) => format!("${n}, %xmm{a}, %xmm{dst}"),
        };
        // The operand size is in the registers, except for `crc32`, whose accumulator hides it.
        let name = if op == E::Crc32 {
            format!("{name}{}", suffix(size))
        } else {
            name.to_string()
        };

        self.line(format_args!("{name}\t{operands}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(f: impl FnOnce(&mut Text<'_>)) -> String {
        let names = |s: SymId, out: &mut String| {
            let _ = write!(out, "sym{}", s.0);
        };
        let mut t = Text::new(&names, 7);

        f(&mut t);
        let Product::Text(s) = t.product() else {
            unreachable!()
        };

        s.to_string()
    }

    #[test]
    fn registers_are_named_by_width() {
        let s = text(|t| {
            t.mov_rr(Size::B1, Gpr::RSI, Gpr::R9);
            t.mov_rr(Size::B2, Gpr::RAX, Gpr::R15);
            t.alu_rr(Alu::Add, Size::B8, Gpr::RDX, Gpr::RCX);
        });

        assert_eq!(
            s,
            "\tmovb\t%r9b, %sil\n\tmovw\t%r15w, %ax\n\taddq\t%rcx, %rdx\n"
        );
    }

    #[test]
    fn memory_operands_and_immediates() {
        let s = text(|t| {
            t.mov_mi(Size::B8, &Mem::base(Gpr::RBP, -16), -1);
            t.mov_rm(
                Size::B4,
                Gpr::RAX,
                &Mem {
                    base: Base::Reg(Gpr::RDI),
                    index: Some((Gpr::RCX, super::super::Scale::S4)),
                    disp: 8,
                },
            );
            t.lea_sym(Gpr::RAX, SymId(3), 8);
            t.mov_ri(Size::B8, Gpr::RAX, 1 << 40);
            t.mov_ri(Size::B8, Gpr::RAX, -5);
            t.mov_ri(Size::B8, Gpr::RAX, 0xffff_ffff);
        });

        assert_eq!(
            s,
            "\tmovq\t$-1, -16(%rbp)\n\tmovl\t8(%rdi,%rcx,4), %eax\n\tleaq\tsym3+8(%rip), %rax\n\tmovabsq\t$1099511627776, %rax\n\tmovq\t$-5, %rax\n\tmovl\t$4294967295, %eax\n"
        );
    }

    #[test]
    fn labels_are_per_unit_and_the_frame_size_is_patched() {
        let names = |_: SymId, _: &mut String| {};
        let mut t = Text::new(&names, 2);
        let l = t.label();
        let frame = t.sub_rsp_patchable();

        t.jcc(Cond::Ne, l);
        t.bind(l);
        t.patch_frame(frame, 48);
        let Product::Text(s) = t.product() else {
            unreachable!()
        };

        assert_eq!(s, "\tsubq\t$48, %rsp\n\tjne\t.L2_0\n.L2_0:\n");
    }
}
