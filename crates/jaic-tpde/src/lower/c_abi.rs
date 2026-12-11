//! C aggregates passed and returned by value (`Sig::c_abi`), by the System V x86-64 rules
//! `jaic::abi` classifies them with. The IR passes such an aggregate as a pointer to it and
//! returns one through its last parameter; across the call it travels in register pieces, copied
//! to the argument area (`byval`), or through the hidden result pointer, and an x87
//! `long double` comes back in `st(0)`.
use std::sync::LazyLock;

use jaic::abi::{self, Arch, Passing, Piece, PieceTy};
use jaic::ir::{AggLayout, Conv, Sig, Val};
use jaic::layout::DataLayout;
use tpde_sys::jai::{self, ArgAttr, Op, Ty};

use super::{Flat, Fx, R, Target, chunks, ty, unsupported};

static DATA: LazyLock<DataLayout> = LazyLock::new(|| {
    "x86_64-unknown-linux-gnu"
        .parse::<jaic::target::Target>()
        .expect("a known target")
        .data_layout()
});

/// How one IR parameter crosses the call.
pub(super) enum Param {
    /// As its value.
    Scalar,
    /// In register pieces of the aggregate it points to.
    Pieces(AggLayout, Vec<Piece>),
    /// As the address of a copy in the argument area.
    ByVal(ArgAttr),
    /// The out-pointer of the aggregate result, which crosses as [`Ret`] says.
    Out,
}

/// How the aggregate result crosses the call.
pub(super) enum Ret {
    /// In register pieces.
    Pieces(AggLayout, Vec<Piece>),
    /// An x87 `long double` in `st(0)`.
    X87(AggLayout),
    /// Through the hidden result pointer, the first argument, which the callee returns.
    Sret,
}

pub(super) struct Plan {
    /// Per IR parameter.
    params: Vec<Param>,
    ret: Option<Ret>,
}

/// Where a function's aggregate result goes when it returns.
#[derive(Clone)]
pub(super) enum Out {
    /// To the hidden result pointer, which is returned.
    Sret(u32),
    /// To this slot, returned in register pieces.
    Pieces(u32, Vec<Piece>),
    /// To this slot, returned in `st(0)`.
    X87(u32),
}

/// The flat parameters of a function that takes or returns a C aggregate by value.
pub(super) struct Arrival {
    /// The first of their [`jai::Module::arg_attrs`].
    pub(super) first_attr: u32,
    pub(super) count: u32,
    /// Per IR parameter in pieces: the pieces' flat parameters.
    pieces: Vec<(usize, Vec<u32>)>,
    sret: Option<u32>,
}

/// How `sig` crosses a call, when it passes or returns a C aggregate by value.
pub(super) fn plan(sig: &Sig) -> R<Option<Plan>> {
    let Some(c) = sig.c_abi.as_deref().filter(|_| sig.conv == Conv::C) else {
        return Ok(None);
    };

    if c.ret.is_none() && c.params.iter().all(Option::is_none) {
        return Ok(None);
    }

    if c.ret_after_this {
        return Err(unsupported("Microsoft C++ member function results"));
    }

    let ret = match &c.ret {
        None => None,
        Some(layout) => Some(
            match abi::classify_ret(Arch::X86_64, layout, &DATA).filter(|_| !c.ret_indirect) {
                None => Ret::Sret,
                Some(pieces) if pieces.iter().any(|p| p.ty == PieceTy::X87) => {
                    Ret::X87(layout.clone())
                }
                Some(pieces) => Ret::Pieces(layout.clone(), registers(pieces)?),
            },
        ),
    };
    let mut budget = abi::RegBudget::new(Arch::X86_64, matches!(ret, Some(Ret::Sret)));
    let mut params = Vec::with_capacity(sig.params.len());

    for (i, &t) in sig.params.iter().enumerate() {
        if ret.is_some() && i == sig.out_index() {
            params.push(Param::Out);
            continue;
        }

        let Some(layout) = c.params.get(i).cloned().flatten() else {
            budget.scalar(t);
            params.push(Param::Scalar);

            continue;
        };
        let passing = if sig.c_varargs {
            abi::classify_vararg(Arch::X86_64, &layout, &DATA)
        } else {
            abi::classify_arg(Arch::X86_64, &layout, &DATA)
        };

        params.push(match budget.aggregate(passing) {
            // An x87 `long double` is passed in memory.
            Passing::Registers(pieces) if pieces.iter().any(|p| p.ty == PieceTy::X87) => {
                Param::ByVal(byval(&layout)?)
            }
            Passing::Registers(pieces) => Param::Pieces(layout, registers(pieces)?),
            Passing::ByVal => Param::ByVal(byval(&layout)?),
            Passing::Indirect => unreachable!("System V passes no aggregate by reference"),
        });
    }

    Ok(Some(Plan {
        params,
        ret,
    }))
}

fn registers(pieces: Vec<Piece>) -> R<Vec<Piece>> {
    match pieces.iter().find(|p| {
        !matches!(
            p.ty,
            PieceTy::I64 | PieceTy::F32 | PieceTy::F64 | PieceTy::V2F32
        )
    }) {
        Some(p) => Err(format!("a C aggregate piece of class {:?}", p.ty).into()),
        None => Ok(pieces),
    }
}

fn byval(layout: &AggLayout) -> R<ArgAttr> {
    if layout.align > 16 {
        return Err(unsupported(
            "a C aggregate aligned to more than 16 bytes passed by value",
        ));
    }

    Ok(ArgAttr {
        size: u32::try_from(layout.size)
            .map_err(|_| unsupported("a C aggregate this large passed by value"))?,
        align: layout.align as u32,
    })
}

/// The flat class of a register piece: two packed `float`s go as the `float64` of their bits.
fn piece_ty(p: Piece) -> Ty {
    match p.ty {
        PieceTy::F32 => Ty::F32,
        PieceTy::F64 | PieceTy::V2F32 => Ty::F64,
        _ => Ty::I64,
    }
}

/// A slot for an aggregate that register pieces are stored to or loaded from whole.
fn piece_slot(f: &mut Flat<'_, '_>, layout: &AggLayout) -> u32 {
    f.slot(layout.size.next_multiple_of(8), layout.align.clamp(8, 16))
}

impl Flat<'_, '_> {
    /// Piece `p` of the `size`-byte aggregate at `addr`, read without going past its end.
    fn load_piece(&mut self, addr: u32, size: u64, p: Piece) -> u32 {
        let t = piece_ty(p);
        let at = self.offset(addr, p.offset);
        let left = size - p.offset;

        if t.is_float() || left >= 8 {
            return self.load(t, at);
        }

        let mut value = None;

        for (offset, ct) in chunks(left) {
            let a = self.offset(at, offset);
            let c = self.load(ct, a);
            let c = self.conv(jai::Conv::ZExt, ct, Ty::I64, c);
            let c = if offset == 0 {
                c
            } else {
                let shift = self.konst(Ty::I64, offset * 8);
                self.bin(jai::Bin::Shl, Ty::I64, c, shift)
            };

            value = Some(match value {
                None => c,
                Some(v) => self.bin(jai::Bin::Or, Ty::I64, v, c),
            });
        }

        value.expect("a piece holds at least one byte")
    }

    /// Store piece `p`, `value`, of the `size`-byte aggregate at `addr`, without going past its
    /// end.
    fn store_piece(&mut self, addr: u32, size: u64, p: Piece, value: u32) {
        let t = piece_ty(p);
        let at = self.offset(addr, p.offset);
        let left = size - p.offset;

        if t.is_float() || left >= 8 {
            self.store(t, at, value);
            return;
        }

        for (offset, ct) in chunks(left) {
            let a = self.offset(at, offset);
            let c = if offset == 0 {
                value
            } else {
                let shift = self.konst(Ty::I64, offset * 8);
                self.bin(jai::Bin::LShr, Ty::I64, value, shift)
            };
            let c = self.conv(jai::Conv::Trunc, Ty::I64, ct, c);

            self.store(ct, a, c);
        }
    }
}

impl Fx<'_, '_> {
    /// A call of `target`, whose signature `sig` passes or returns a C aggregate by value as
    /// `plan` says, with IR arguments `args`; returns the results.
    pub(super) fn call_c_abi(
        &mut self,
        target: Target,
        sig: &Sig,
        plan: &Plan,
        args: &[Val],
    ) -> R<Vec<(u32, Ty)>> {
        let out = match plan.ret {
            Some(_) => Some(self.get_i64(args[sig.out_index()])?),
            None => None,
        };
        let mut argv = Vec::with_capacity(args.len() + 1);
        let mut attrs = Vec::with_capacity(args.len() + 1);

        if let (Some(Ret::Sret), Some(out)) = (&plan.ret, out) {
            argv.push(out);
            attrs.push(ArgAttr::default());
        }

        for (i, &a) in args.iter().enumerate() {
            match plan.params.get(i) {
                Some(Param::Out) => {}
                Some(Param::Pieces(layout, pieces)) => {
                    let p = self.get_i64(a)?;

                    for &piece in pieces {
                        argv.push(self.f.load_piece(p, layout.size, piece));
                        attrs.push(ArgAttr::default());
                    }
                }
                Some(Param::ByVal(attr)) => {
                    argv.push(self.get_i64(a)?);
                    attrs.push(*attr);
                }
                Some(Param::Scalar) => {
                    let (v, have) = self.get(a)?;

                    argv.push(self.f.coerce_arg(v, have, ty(sig.params[i])?));
                    attrs.push(ArgAttr::default());
                }
                // A C-variadic call's extra arguments go as the classes they are.
                None => {
                    argv.push(self.get(a)?.0);
                    attrs.push(ArgAttr::default());
                }
            }
        }

        let vararg = sig.c_varargs;

        Ok(match (&plan.ret, out) {
            (Some(Ret::Pieces(layout, pieces)), Some(out)) => {
                let tys: Vec<Ty> = pieces.iter().map(|&p| piece_ty(p)).collect();
                let res = self.f.call_abi(target, &argv, &attrs, None, &tys, vararg);

                for (v, &p) in res.into_iter().zip(pieces) {
                    self.f.store_piece(out, layout.size, p, v);
                }

                Vec::new()
            }
            (Some(Ret::X87(_)), Some(out)) => {
                self.f
                    .call_abi(target, &argv, &attrs, Some(out), &[], vararg);
                Vec::new()
            }
            (Some(Ret::Sret), _) => {
                self.f.call_abi(target, &argv, &attrs, None, &[], vararg);
                Vec::new()
            }
            _ => {
                let returns = sig.returns.iter().map(|&t| ty(t)).collect::<R<Vec<_>>>()?;
                let res = self
                    .f
                    .call_abi(target, &argv, &attrs, None, &returns, vararg);

                res.into_iter().zip(returns).collect()
            }
        })
    }

    /// The flat parameters of this function, whose signature passes or returns a C aggregate by
    /// value as `plan` says.
    pub(super) fn c_params(&mut self, plan: &Plan) -> R<Arrival> {
        let mut attrs = Vec::with_capacity(plan.params.len() + 1);
        let mut pieces = Vec::new();
        let sret = matches!(plan.ret, Some(Ret::Sret)).then(|| {
            attrs.push(ArgAttr::default());
            self.f.new_val(Ty::I64)
        });

        for (i, param) in plan.params.iter().enumerate() {
            match param {
                Param::Out => {}
                Param::Pieces(_, ps) => {
                    let vals = ps.iter().map(|&p| self.f.new_val(piece_ty(p))).collect();

                    attrs.extend(ps.iter().map(|_| ArgAttr::default()));
                    pieces.push((i, vals));
                }
                Param::ByVal(attr) => {
                    self.vals[i] = Some((self.f.new_val(Ty::I64), Ty::I64));
                    attrs.push(*attr);
                }
                Param::Scalar => {
                    let t = ty(self.func.sig.params[i])?;

                    self.vals[i] = Some((self.f.new_val(t), t));
                    attrs.push(ArgAttr::default());
                }
            }
        }

        Ok(Arrival {
            first_attr: self.f.attrs(&attrs),
            count: attrs.len() as u32,
            pieces,
            sret,
        })
    }

    /// In the entry block: store the parameters that came in register pieces to slots, which the
    /// IR parameters point to, and give the aggregate result its place.
    pub(super) fn c_entry(&mut self, plan: &Plan, arrival: Arrival) {
        for (i, vals) in arrival.pieces {
            let Param::Pieces(layout, pieces) = &plan.params[i] else {
                unreachable!("only parameters in pieces arrive in pieces");
            };
            let slot = piece_slot(&mut self.f, layout);

            for (&p, v) in pieces.iter().zip(vals) {
                let at = self.f.offset(slot, p.offset);

                self.f.store(piece_ty(p), at, v);
            }

            self.vals[i] = Some((slot, Ty::I64));
        }

        let Some(ret) = &plan.ret else {
            return;
        };
        let out = match ret {
            Ret::Sret => Out::Sret(arrival.sret.expect("a hidden result pointer")),
            Ret::Pieces(layout, pieces) => {
                Out::Pieces(piece_slot(&mut self.f, layout), pieces.clone())
            }
            Ret::X87(layout) => Out::X87(piece_slot(&mut self.f, layout)),
        };
        let addr = match out {
            Out::Sret(a) | Out::Pieces(a, _) | Out::X87(a) => a,
        };

        self.vals[self.func.sig.out_index()] = Some((addr, Ty::I64));
        self.c_out = Some(out);
    }

    /// Return the C aggregate result.
    pub(super) fn c_ret(&mut self) {
        let out = self
            .c_out
            .clone()
            .expect("a function returning a C aggregate");

        match &out {
            Out::Sret(ptr) => {
                self.f.inst(Op::Ret, 0, Ty::I64, &[*ptr], &[]);
            }
            Out::Pieces(slot, pieces) => {
                let vals: Vec<u32> = pieces
                    .iter()
                    .map(|&p| {
                        let at = self.f.offset(*slot, p.offset);
                        self.f.load(piece_ty(p), at)
                    })
                    .collect();

                self.f.inst(Op::Ret, 0, Ty::I64, &vals, &[]);
            }
            Out::X87(slot) => {
                self.f.inst(Op::Ret, 0, Ty::I64, &[*slot], &[]).flags = jai::RET_X87;
            }
        }
    }
}
