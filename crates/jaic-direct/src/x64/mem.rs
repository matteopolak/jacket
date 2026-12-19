//! Copies and fills of memory with the scratch registers only.
use jaic_asm::Prec;
use jaic_asm::x64::{Alu, Base, Emit, Gpr, Mem, Shift, Size};

use super::lower::{UNROLL, X64Lower, plus};

impl<E: Emit> X64Lower<'_, E> {
    pub(super) fn at(r: Gpr) -> Mem {
        Mem::base(r, 0)
    }

    /// `load_bytes` from an address based on `r11` (the piece source of a call's aggregate
    /// argument), so with no scratch register: a 3-byte tail is put together in `dst` with a
    /// 16-bit `or`; for 5 to 7 bytes, the bytes past the first four go together in `dst` and wait
    /// on the stack while the first four are loaded. Reads nothing past `bytes`.
    pub(super) fn load_bytes_without_r11(&mut self, dst: Gpr, m: &Mem, bytes: u32) {
        match bytes {
            1 => self.e.movzx_rm(Size::B1, dst, m),
            2 => self.e.movzx_rm(Size::B2, dst, m),
            4 => self.e.mov_rm(Size::B4, dst, m),
            8 => self.e.mov_rm(Size::B8, dst, m),
            3 => {
                self.e.movzx_rm(Size::B1, dst, &plus(m, 2));
                self.e.shift_ri(Shift::Shl, Size::B4, dst, 16);
                self.e.alu_rm(Alu::Or, Size::B2, dst, m);
            }
            _ => {
                match bytes {
                    5 => self.e.movzx_rm(Size::B1, dst, &plus(m, 4)),
                    6 => self.e.movzx_rm(Size::B2, dst, &plus(m, 4)),
                    _ => {
                        self.e.movzx_rm(Size::B1, dst, &plus(m, 6));
                        self.e.shift_ri(Shift::Shl, Size::B4, dst, 16);
                        self.e.alu_rm(Alu::Or, Size::B2, dst, &plus(m, 4));
                    }
                }

                self.e.shift_ri(Shift::Shl, Size::B8, dst, 32);
                self.e.push(dst);

                // The push moved `rsp`: an address based on it is 8 bytes further.
                let low = if m.base == Base::Reg(Gpr::RSP) {
                    plus(m, 8)
                } else {
                    *m
                };

                self.e.mov_rm(Size::B4, dst, &low);
                self.e.alu_rm(Alu::Or, Size::B8, dst, &Self::at(Gpr::RSP));
                self.e.alu_ri(Alu::Add, Size::B8, Gpr::RSP, 8);
            }
        }
    }

    /// A byte or word move of a copy's tail through a general register that is not a base.
    fn small_copy(&mut self, size: Size, dst: &Mem, src: &Mem) {
        let uses = |m: &Mem, r: Gpr| m.base == Base::Reg(r) || m.index.is_some_and(|i| i.0 == r);
        let free = !uses(dst, Gpr::R11) && !uses(src, Gpr::R11);

        if free {
            self.e.movzx_rm(size, Gpr::R11, src);
            self.e.mov_mr(size, dst, Gpr::R11);

            return;
        }

        let adjust = |m: &Mem| {
            if m.base == Base::Reg(Gpr::RSP) {
                plus(m, 8)
            } else {
                *m
            }
        };

        self.e.push(Gpr::RAX);
        self.e.movzx_rm(size, Gpr::RAX, &adjust(src));
        self.e.mov_mr(size, &adjust(dst), Gpr::RAX);
        self.e.pop(Gpr::RAX);
    }

    /// Copies `size` bytes; touches only `r11`, `xmm15`, and registers it saves on the stack.
    pub(super) fn copy_mem(&mut self, dst: &Mem, src: &Mem, size: u64) {
        if size == 0 {
            return;
        }

        if size <= UNROLL {
            let size = size as i32;
            let mut at = 0;

            while at + 16 <= size {
                self.e.movdqu_rm(self.xs, &plus(src, at));
                self.e.movdqu_mr(&plus(dst, at), self.xs);
                at += 16;
            }

            let left = size - at;

            // The tail as one or two overlapping moves.
            let (width, prec) = match left {
                0 => return,
                9..=15 => {
                    let last = size - 16;

                    if size >= 16 {
                        self.e.movdqu_rm(self.xs, &plus(src, last));
                        self.e.movdqu_mr(&plus(dst, last), self.xs);

                        return;
                    }

                    (8, Prec::F64)
                }
                8 => (8, Prec::F64),
                4..=7 => (4, Prec::F32),
                _ => (0, Prec::F32),
            };

            if width == 0 {
                if left >= 2 {
                    self.small_copy(Size::B2, &plus(dst, at), &plus(src, at));
                    self.small_copy(Size::B2, &plus(dst, size - 2), &plus(src, size - 2));
                } else {
                    self.small_copy(Size::B1, &plus(dst, at), &plus(src, at));
                }

                return;
            }

            self.e.fmov_rm(prec, self.xs, &plus(src, at));
            self.e.fmov_mr(prec, &plus(dst, at), self.xs);

            if left > width {
                self.e.fmov_rm(prec, self.xs, &plus(src, size - width));
                self.e.fmov_mr(prec, &plus(dst, size - width), self.xs);
            }

            return;
        }

        let saved = [Gpr::RDI, Gpr::RSI, Gpr::RCX];
        let shift = |m: &Mem| {
            if m.base == Base::Reg(Gpr::RSP) {
                plus(m, 24)
            } else {
                *m
            }
        };

        self.e.lea(Gpr::R11, src);

        for r in saved {
            self.e.push(r);
        }

        self.e.lea(Gpr::RDI, &shift(dst));
        self.e.mov_rr(Size::B8, Gpr::RSI, Gpr::R11);
        self.e.mov_ri(Size::B8, Gpr::RCX, size as i64);
        self.e.rep_movsb();

        for r in saved.into_iter().rev() {
            self.e.pop(r);
        }
    }

    /// Zeroes `size` bytes; touches only `xmm15` and registers it saves on the stack.
    pub(super) fn zero_mem(&mut self, dst: &Mem, size: u64) {
        if size == 0 {
            return;
        }

        if size <= UNROLL {
            let size = size as i32;
            let mut at = 0;

            if size >= 16 {
                self.e.fxor(Prec::F64, self.xs, self.xs);
            }

            while at + 16 <= size {
                self.e.movdqu_mr(&plus(dst, at), self.xs);
                at += 16;
            }

            if at < size && size >= 16 {
                self.e.movdqu_mr(&plus(dst, size - 16), self.xs);
                return;
            }

            while at < size {
                let (s, n) = match size - at {
                    8.. => (Size::B8, 8),
                    4..=7 => (Size::B4, 4),
                    2 | 3 => (Size::B2, 2),
                    _ => (Size::B1, 1),
                };

                self.e.mov_mi(s, &plus(dst, at), 0);
                at += n;
            }

            return;
        }

        let saved = [Gpr::RDI, Gpr::RCX, Gpr::RAX];
        let dst = if dst.base == Base::Reg(Gpr::RSP) {
            plus(dst, 24)
        } else {
            *dst
        };

        self.e.lea(Gpr::R11, &dst);

        for r in saved {
            self.e.push(r);
        }

        self.e.mov_rr(Size::B8, Gpr::RDI, Gpr::R11);
        self.e.alu_rr(Alu::Xor, Size::B4, Gpr::RAX, Gpr::RAX);
        self.e.mov_ri(Size::B8, Gpr::RCX, size as i64);
        self.e.rep_stosb();

        for r in saved.into_iter().rev() {
            self.e.pop(r);
        }
    }
}
