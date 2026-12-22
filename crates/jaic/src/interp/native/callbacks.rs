//! Native entry points for interpreted procedures handed to native code (`qsort` comparators,
//! GLFW and SDL callbacks, a plugin's allocator).
//!
//! The value of a procedure is a stub (`stubs.rs`, `Interp::proc_value`): an address native
//! code calls with the procedure's own ABI, the platform's C one for `#c_call` and the Jai one
//! (`jai.rs`) otherwise. There is no limit on how many there are. A call unpacks its arguments
//! the way `call` packs them and re-enters the interpreter through its `Gate` (the thread
//! scheduler), from whichever thread native code calls it on.
use std::cell::Cell;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use super::X86_64;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
use super::jai;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
use super::stubs::Frame;
#[cfg(not(all(windows, target_arch = "x86_64")))]
use super::{read_bytes, skips_register, stack_aligned, write_bytes};
use crate::abi::Arch;
#[cfg(not(all(windows, target_arch = "x86_64")))]
use crate::abi::{self, Passing};
#[cfg(not(all(windows, target_arch = "x86_64")))]
use crate::abi::{Piece, PieceTy};
use crate::fxhash::HashMap;
use crate::interp::Trap;
#[cfg(not(all(windows, target_arch = "x86_64")))]
use crate::interp::word_or_zero;
#[cfg(not(all(windows, target_arch = "x86_64")))]
use crate::ir::AggLayout;
use crate::ir::{Conv, FuncId, Sig, Ty};
use crate::layout::DataLayout;

#[cfg(all(windows, target_arch = "x86_64"))]
mod win64;

/// Runs an interpreted procedure on behalf of a thunk.
pub(crate) type Reenter<'a> = dyn FnMut(FuncId, &[u64]) -> Result<Vec<u64>, Trap> + 'a;

thread_local! {
    /// The interpreter (its scheduler's `key`) and scheduler thread whose native call is in
    /// progress on this OS thread; `(0, 0)` outside one. A thunk entered anywhere else was
    /// called on a thread C started (an audio thread).
    static CALLER: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

/// Run `f`, a native call that scheduler thread `caller.1` of interpreter `caller.0` makes, on
/// this OS thread.
pub(crate) fn calling_out<T>(caller: (usize, usize), f: impl FnOnce() -> T) -> T {
    let outer = CALLER.with(|c| c.replace(caller));
    let out = f();

    CALLER.with(|c| c.set(outer));
    out
}

/// The native call in progress on this OS thread (see `CALLER`).
pub(crate) fn caller() -> (usize, usize) {
    CALLER.with(Cell::get)
}

/// What a thunk enters: the interpreter's thread scheduler (`interp/threads.rs`). Only the
/// thread holding its baton runs interpreted code, whichever thread C calls the thunk on.
pub(crate) trait Gate: Send + Sync {
    /// Take the baton on this thread, call `f` with a way to run procedures of `program`, and
    /// give the baton back.
    fn run(&self, program: u64, f: &mut dyn FnMut(&mut Reenter<'_>)) -> Result<(), String>;

    /// `trap`, raised by a procedure of `program` that C called, as the text of a report.
    fn describe(&self, program: u64, trap: &Trap) -> String;
}

/// Run `f` through `gate`. A trap in the procedure ends the process: it cannot unwind through
/// the C code that called it.
fn enter<T>(
    gate: &dyn Gate,
    program: u64,
    f: impl FnOnce(&mut Reenter<'_>) -> Result<T, Trap>,
) -> T {
    let mut f = Some(f);
    let mut out = None;
    let entered = gate.run(program, &mut |reenter| {
        if let Some(f) = f.take() {
            out = Some(f(reenter));
        }
    });

    if let Err(m) = entered {
        fatal(&m)
    }

    match out {
        Some(Ok(value)) => value,
        Some(Err(trap)) => fatal(&gate.describe(program, &trap)),
        None => fatal("the interpreter did not run a procedure C called"),
    }
}

fn same_gate(a: &Arc<dyn Gate>, b: &Arc<dyn Gate>) -> bool {
    std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b))
}

/// Free every thunk made for `gate`'s interpreter.
pub(crate) fn release(gate: &Arc<dyn Gate>) {
    let mut table = table();
    let Table {
        records,
        free,
        numbers,
    } = &mut *table;

    for (number, record) in records.iter_mut().enumerate() {
        if record.as_ref().is_some_and(|r| same_gate(&r.gate, gate)) {
            let gone = record.take().expect("just matched");

            numbers.remove(&(gone.program, gone.func));
            free.push(number);
        }
    }
}

/// What the stub of one number runs.
struct Record {
    program: u64,
    gate: Arc<dyn Gate>,
    func: FuncId,
    sig: Sig,
    name: String,
    /// Why native code cannot run this procedure; calling it ends the process with that.
    refused: Option<String>,
}

#[derive(Default)]
struct Table {
    records: Vec<Option<Arc<Record>>>,
    free: Vec<usize>,
    numbers: HashMap<(u64, FuncId), usize>,
}

/// The records behind the stubs, by stub number.
///
/// This has to be a process-wide table: a stub is a fixed code address that native code may
/// call from any thread at any time, and the only state it can reach is a static.
static TABLE: LazyLock<Mutex<Table>> = LazyLock::new(Mutex::default);

fn table() -> MutexGuard<'static, Table> {
    TABLE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Why native code cannot run a procedure of `sig`, when it cannot.
fn refusal(sig: &Sig) -> Option<String> {
    if sig.c_varargs {
        return Some("a variadic procedure cannot be called from C in the interpreter".into());
    }

    // The stubs receive 64-bit float registers and cannot return a `long double` in `st(0)`.
    let wide = |l: &crate::ir::AggLayout| {
        l.fields
            .iter()
            .any(|&(_, t)| matches!(t, Ty::F80 | Ty::F128))
    };
    let cabi = sig.c_abi.as_deref();

    cabi.is_some_and(|c| c.ret.iter().chain(c.params.iter().flatten()).any(wide)).then(|| {
        "a procedure passing a long double wider than float64 cannot be called from C in the interpreter (it works in a native build)"
            .into()
    })
}

/// The native address of interpreted procedure `func` (`name`) of `program` (an identity for
/// the program whose function ids these are), run by the interpreter behind `gate`, and why
/// calling it fails, when it does. The same procedure always gets the same address while that
/// interpreter lives. An error when this host can make no such address.
pub(crate) fn callback_addr(
    gate: &Arc<dyn Gate>,
    program: u64,
    func: FuncId,
    sig: &Sig,
    name: &str,
) -> Result<(u64, Option<String>), String> {
    Arch::host().ok_or("native callbacks are not available on this CPU")?;
    let mut table = table();
    let known = table.numbers.get(&(program, func)).copied();
    let number = known
        .or_else(|| table.free.pop())
        .unwrap_or(table.records.len());
    let addr = stub_address(number)
        .ok_or("the host gives the interpreter no executable memory for a callback")?;
    let record = Record {
        program,
        // A later interpreter running the same program takes the stub over.
        gate: gate.clone(),
        func,
        sig: sig.clone(),
        name: name.to_string(),
        refused: refusal(sig),
    };
    let refused = record.refused.clone();

    if number == table.records.len() {
        table.records.push(None);
    }

    table.records[number] = Some(Arc::new(record));
    table.numbers.insert((program, func), number);
    Ok((addr, refused))
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
fn stub_address(number: usize) -> Option<u64> {
    super::stubs::address(number)
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
fn stub_address(_: usize) -> Option<u64> {
    None
}

/// Run the procedure of stub `number` with the arguments in `frame`, and leave its results there.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
pub(super) extern "C" fn dispatch(number: u64, frame: &mut Frame) {
    let record = {
        let table = table();

        table.records.get(number as usize).cloned().flatten()
    };
    let Some(record) = record else {
        fatal("C called a procedure of an interpreter that has finished")
    };

    if let Some(why) = &record.refused {
        fatal(&format!("`{}`: {why}", record.name))
    }

    (frame.out_ints, frame.out_floats) = ([0; 2], [0; 4]);
    enter(&*record.gate, record.program, |reenter| {
        match record.sig.conv {
            Conv::Jai => jai_callback(reenter, record.func, &record.sig, frame),
            Conv::C => c_callback(reenter, record.func, &record.sig, frame),
        }
    });
}

/// Abandon the process: an error inside a callback cannot unwind through C frames.
fn fatal(message: &str) -> ! {
    crate::progress::release();
    eprintln!("error: in a procedure called from C: {message}");
    std::process::exit(1)
}

/// Arguments in the order the C ABI assigns them, consumed like `Regs` fills them.
struct Incoming {
    ints: Vec<u64>,
    floats: [u64; 8],
    /// The caller's stack arguments, read only as far as the signature goes.
    stack: *const u64,
    ni: usize,
    nf: usize,
    ns: usize,
    /// As `Regs::tail`: bytes of the last stack slot packed arguments used.
    tail: usize,
}

impl Incoming {
    fn slot(&self, i: usize) -> u64 {
        // SAFETY: the caller passed every stack argument the signature has, and this reads no
        // further.
        unsafe { self.stack.add(i).read() }
    }

    fn stack(&mut self) -> u64 {
        let v = self.slot(self.ns);

        self.ns += 1;
        self.tail = 0;
        v
    }

    /// A stack argument smaller than 8 bytes, where Apple's arm64 ABI packs it (`Regs::packed`).
    fn packed(&mut self, size: usize) -> u64 {
        let at = self.tail.next_multiple_of(size);
        let mask = (1u64 << (size * 8)) - 1;

        if self.tail == 0 || at + size > 8 {
            let v = self.stack();

            self.tail = size;

            return v & mask;
        }

        self.tail = at + size;
        let slot = self.slot(self.ns - 1);
        (slot >> (at * 8)) & mask
    }

    fn int(&mut self) -> u64 {
        if self.ni == self.ints.len() {
            return self.stack();
        }

        self.ni += 1;
        self.ints[self.ni - 1]
    }

    fn float(&mut self) -> u64 {
        if self.nf == 8 {
            return self.stack();
        }

        self.nf += 1;
        self.floats[self.nf - 1]
    }

    /// The next scalar argument of type `ty`.
    fn scalar(&mut self, ty: Ty, host: &DataLayout) -> u64 {
        let full = if ty.is_float() {
            self.nf == 8
        } else {
            self.ni == self.ints.len()
        };

        if full && super::PACKED_STACK && ty.size(host) < 8 {
            return self.packed(ty.size(host) as usize);
        }

        if ty.is_float() {
            self.float()
        } else {
            self.int()
        }
    }

    #[cfg(not(all(windows, target_arch = "x86_64")))]
    fn fits(&self, pieces: &[Piece], layout: &AggLayout) -> bool {
        let ints = pieces.iter().filter(|p| p.ty == PieceTy::I64).count();
        let first = self.ni + usize::from(skips_register(self.ni, pieces, layout));

        first + ints <= self.ints.len() && self.nf + pieces.len() - ints <= 8
    }

    /// As `Regs::skip_to_even`.
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    fn skip_to_even(&mut self, pieces: &[Piece], layout: &AggLayout) {
        self.ni += usize::from(skips_register(self.ni, pieces, layout));
    }

    /// As `Regs::align_stack`: the next stack argument is at an even slot.
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    fn align_stack(&mut self) {
        self.tail = 0;
        self.ns = self.ns.next_multiple_of(2);
    }

    /// As `Regs::exhaust`.
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    fn exhaust(&mut self, pieces: &[Piece]) {
        if X86_64 {
            return;
        }

        if pieces.iter().any(|p| p.ty == PieceTy::I64) {
            self.ni = self.ints.len();
        } else {
            self.nf = 8;
        }
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn piece_size(p: &Piece, size: u64) -> u64 {
    let width = if p.ty == PieceTy::F32 {
        4
    } else {
        8
    };
    width.min(size - p.offset)
}

/// Run a Jai-convention procedure: scalar arguments, and results in the next integer or float
/// result register of their class (`native/jai.rs`).
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
fn jai_callback(
    reenter: &mut Reenter<'_>,
    func: FuncId,
    sig: &Sig,
    frame: &mut Frame,
) -> Result<(), Trap> {
    let host = DataLayout::host();
    let mut args = Vec::with_capacity(sig.params.len());

    if cfg!(all(windows, target_arch = "x86_64")) {
        // Positional slots; the first four floats are in the XMM registers.
        for (i, &ty) in sig.params.iter().enumerate() {
            let word = if ty.is_float() && i < 4 {
                frame.floats[i]
            } else {
                // SAFETY: the caller passed every slot the signature has.
                unsafe { frame.stack.add(i).read() }
            };

            args.push(jai::narrow(ty, word));
        }
    } else {
        let int_regs = if X86_64 {
            6
        } else {
            8
        };
        let mut incoming = Incoming {
            ints: frame.ints[..int_regs].to_vec(),
            floats: frame.floats,
            stack: frame.stack,
            ni: 0,
            nf: 0,
            ns: 0,
            tail: 0,
        };

        for &ty in &sig.params {
            args.push(jai::narrow(ty, incoming.scalar(ty, &host)));
        }
    }

    let returned = reenter(func, &args)?;

    let (mut ni, mut nf) = (0, 0);

    for (&ty, word) in sig.returns.iter().zip(returned) {
        if ty.is_float() {
            frame.out_floats[nf] = word;
            nf += 1;
        } else {
            frame.out_ints[ni] = word;
            ni += 1;
        }
    }

    Ok(())
}

/// Run a `#c_call` procedure under System V or AAPCS64.
#[cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(all(windows, target_arch = "x86_64"))
))]
fn c_callback(
    reenter: &mut Reenter<'_>,
    func: FuncId,
    sig: &Sig,
    frame: &mut Frame,
) -> Result<(), Trap> {
    // `callback_addr` makes stubs only on CPUs it knows.
    let arch = Arch::host().expect("a stub on an unknown CPU");
    let host = DataLayout::host();
    let cabi = sig.c_abi.as_deref();
    let ret_layout = cabi.and_then(|c| c.ret.as_ref());
    let forced_sret = cabi.is_some_and(|c| c.ret_indirect);
    let pieces = ret_layout
        .filter(|_| !forced_sret)
        .and_then(|l| abi::classify_ret(arch, l, &host));
    let sret = ret_layout.is_some() && pieces.is_none();
    // MSVC on arm64 passes a non-POD result's address in x0, like the first argument, and a
    // member function's in x1, after its object.
    let in_register = sret && (X86_64 || arch == Arch::Win64Arm && forced_sret);
    let x8 = (sret && !in_register).then_some(frame.x8);
    let words = invoke(
        reenter,
        func,
        sig,
        sret,
        x8,
        frame.ints,
        frame.floats,
        frame.stack,
    )?;

    if sret {
        // The result is written; x86-64 and arm64 Windows also return the pointer.
        if in_register {
            frame.out_ints[0] = word_or_zero(&words, 0);
        }
    } else if let Some(pieces) = pieces {
        let (mut ni, mut nf) = (0, 0);

        for (piece, word) in pieces.iter().zip(words) {
            if piece.ty == PieceTy::I64 {
                frame.out_ints[ni] = word;
                ni += 1;
            } else {
                frame.out_floats[nf] = word;
                nf += 1;
            }
        }
    } else if sig.returns.first().is_some_and(|t| t.is_float()) {
        frame.out_floats[0] = word_or_zero(&words, 0);
    } else {
        frame.out_ints[0] = word_or_zero(&words, 0);
    }

    Ok(())
}

#[cfg(all(windows, target_arch = "x86_64"))]
use win64::c_callback;

#[cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(all(windows, target_arch = "x86_64"))
))]
#[expect(
    clippy::too_many_arguments,
    reason = "the register and stack slots a native callback was entered with, plus the interpreter state"
)]
fn invoke(
    reenter: &mut Reenter<'_>,
    func: FuncId,
    sig: &Sig,
    sret: bool,
    x8: Option<u64>,
    ints: [u64; 8],
    floats: [u64; 8],
    stack: *const u64,
) -> Result<Vec<u64>, Trap> {
    // `callback_addr` makes thunks only on CPUs it knows.
    let arch = Arch::host().expect("a thunk on an unknown CPU");
    // A callback from C follows the host's C ABI, whatever the program's own layout.
    let host = DataLayout::host();
    let cabi = sig.c_abi.as_deref();
    let ret_layout = cabi.and_then(|c| c.ret.as_ref());
    // x86-64 has six integer argument registers (the hidden result pointer takes the first).
    let int_regs = if X86_64 {
        6
    } else {
        8
    };
    // The hidden result pointer in an integer register: the first, or for a Microsoft C++
    // member function the one after its object.
    let out_reg =
        (sret && x8.is_none()).then(|| usize::from(cabi.is_some_and(|c| c.ret_after_this)));
    let mut arguments = ints[..int_regs].to_vec();

    if let Some(at) = out_reg {
        arguments.remove(at);
    }

    let mut incoming = Incoming {
        ints: arguments,
        floats,
        stack,
        ni: 0,
        nf: 0,
        ns: 0,
        tail: 0,
    };
    // By-value aggregates are rebuilt in memory; the IR passes their addresses.
    let mut buffers: Vec<Vec<u64>> = Vec::new();
    let mut args = Vec::with_capacity(sig.params.len());
    let count = sig.params.len() - ret_layout.is_some() as usize;

    for (i, param) in sig.params[..count].iter().enumerate() {
        let Some(layout) = cabi.and_then(|c| c.params.get(i)).and_then(Option::as_ref) else {
            args.push(jai::narrow(*param, incoming.scalar(*param, &host)));
            continue;
        };
        let mut buffer = vec![0u64; layout.size.div_ceil(8).max(1) as usize];
        let base = buffer.as_mut_ptr() as u64;

        match abi::classify_arg(arch, layout, &host) {
            Passing::Registers(pieces) if incoming.fits(&pieces, layout) => {
                incoming.skip_to_even(&pieces, layout);

                for p in &pieces {
                    let v = if p.ty == PieceTy::I64 {
                        incoming.int()
                    } else {
                        incoming.float()
                    };

                    // SAFETY: the buffer holds `layout.size` bytes.
                    unsafe { write_bytes(base + p.offset, v, piece_size(p, layout.size)) };
                }
            }
            // The caller's copy, passed by address.
            Passing::Indirect => {
                args.push(incoming.int());
                continue;
            }
            Passing::Registers(pieces) => {
                incoming.exhaust(&pieces);

                if super::packed_floats(&pieces) {
                    for p in &pieces {
                        let v = incoming.packed(4);

                        // SAFETY: the buffer holds `layout.size` bytes.
                        unsafe { write_bytes(base + p.offset, v, 4) };
                    }
                } else {
                    if stack_aligned(&pieces, layout) {
                        incoming.align_stack();
                    }

                    for w in &mut buffer {
                        *w = incoming.stack();
                    }
                }
            }
            Passing::ByVal => {
                if layout.align >= 16 {
                    incoming.align_stack();
                }

                for w in &mut buffer {
                    *w = incoming.stack();
                }
            }
        }

        args.push(base);
        buffers.push(buffer);
    }

    let Some(layout) = ret_layout else {
        return reenter(func, &args);
    };
    let mut result = vec![0u64; layout.size.div_ceil(8).max(1) as usize];
    let base = result.as_mut_ptr() as u64;

    args.push(base);
    reenter(func, &args)?;
    drop(buffers);

    if sret {
        let out = x8.unwrap_or(ints[out_reg.unwrap_or(0)]);

        // SAFETY: the caller's result buffer holds `layout.size` bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(base as *const u8, out as *mut u8, layout.size as usize);
        };

        return Ok(vec![out]);
    }

    let pieces = abi::classify_ret(arch, layout, &host).unwrap_or_default();

    // SAFETY: `result` holds `layout.size` bytes.
    Ok(pieces
        .iter()
        .map(|p| unsafe { read_bytes(base + p.offset, piece_size(p, layout.size)) })
        .collect())
}
