//! Ours: which accesses the x86-64 lowering leaves without a null check because the pointer was
//! read from a local variable that only holds real addresses (`func/locals.rs`).
use jaic::ir::{BinOp, ConvOp, Ty};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via};
use x64_common::{main_only, opaque};

mod x64_common;

/// What the body of a [`locals_checks`] program does to the pointer variable `p`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Variable {
    /// Every store puts the address of a slot in it, and every path to a read has stored.
    Real,
    /// Only one of the two paths to the read stores it.
    StoredOnOnePath,
    /// One store puts a pointer of unknown origin in it.
    HoldsUnknown,
    /// Its address is stored somewhere, so it can be written from there.
    Escapes,
    /// As `Real`, and the read goes through what it holds plus more than a page.
    ReadFarFrom,
}

/// A program that stores the address of an array slot in a variable, then in another block reads
/// the variable and loads through what it holds, twice, as a `for *` loop does; and how many
/// null checks its `main` has.
fn locals_checks(variable: Variable) -> usize {
    let mut p = main_only(move |b, _| {
        let array = b.slot(16, 8);
        let p = b.slot(8, 8);
        let other = b.slot(8, 8);
        let (store, skip, read) = (b.new_block(), b.new_block(), b.new_block());
        let cond = b.iconst(Ty::I64, 1);
        let cond = opaque(b, Ty::I64, cond);

        b.branch(cond, store, skip);

        for (block, stores) in [(store, true), (skip, variable != Variable::StoredOnOnePath)] {
            b.switch_to(block);

            if stores {
                let base = b.slot_addr(array);
                let eight = b.iconst(Ty::I64, 8);
                let element = b.ptr_add(base, eight);
                let at = b.slot_addr(p);

                b.store(Ty::Ptr, at, element);
            }

            b.jump(read);
        }

        b.switch_to(read);

        if variable == Variable::HoldsUnknown {
            let base = b.slot_addr(array);
            let unknown = opaque(b, Ty::I64, base);
            let at = b.slot_addr(p);

            b.store(Ty::Ptr, at, unknown);
        }

        if variable == Variable::Escapes {
            let address = b.slot_addr(p);
            let at = b.slot_addr(other);

            b.store(Ty::Ptr, at, address);
        }

        let mut sum = b.iconst(Ty::I64, 0);

        for _ in 0..2 {
            let at = b.slot_addr(p);
            let mut held = b.load(Ty::Ptr, at);

            if variable == Variable::ReadFarFrom {
                let far = b.iconst(Ty::I64, 8192);

                held = b.ptr_add(held, far);
            }

            let v = b.load(Ty::I8, held);
            let v = b.conv(ConvOp::ZExt, Ty::I8, Ty::I64, v);

            sum = b.bin(BinOp::Add, Ty::I64, sum, v);
        }

        b.ret(vec![sum]);
    });

    for f in p.funcs.iter_mut().flatten() {
        f.null_checks = true;
    }

    let linux = Target::new(TargetOs::Linux, TargetCpu::X64);
    let text = test_support::direct::build(Input::Program(p), linux, Via::Objects).unwrap();
    let text = test_support::direct::disassemble(&text).unwrap();

    text.matches("cmpq\t$4096,").count()
}

#[test]
fn a_variable_that_only_holds_real_addresses_is_not_checked_through() {
    assert_eq!(locals_checks(Variable::Real), 0);
}

#[test]
fn a_variable_that_may_hold_something_else_is_checked_through() {
    for variable in [
        Variable::StoredOnOnePath,
        Variable::HoldsUnknown,
        Variable::Escapes,
        Variable::ReadFarFrom,
    ] {
        assert_eq!(locals_checks(variable), 2, "{variable:?}");
    }
}
