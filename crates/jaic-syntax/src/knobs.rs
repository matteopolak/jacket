//! Process-wide performance and diagnostic switches, set once at startup.
//!
//! They come from `jaic` flags (`-threads`, `-parse_threads`, `-serial_parse`, `-profile`, `-coverage`,
//! and the `-dev_*` flags that study the compiler itself) and, through `jacket`, from the
//! `[experimental]` table of `jacket.toml`. Nothing here changes what a program means; the
//! settings are read in places far from the options a compile carries (the interpreter, the
//! parser's worker threads), so they live in one `OnceLock` rather than in every signature.
//!
//! Call [`set`] before the first compile; a later call is ignored. Without one, [`get`] is the
//! default (everything off), which is what the language server and tests see.
use std::sync::OnceLock;

/// What the interpreter counts per procedure (`interp/profile.rs`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Off,
    /// Calls, blocks and IR instructions in the unoptimized control flow.
    Counts,
    /// The same on the straightened code, with the interpreter's own ops counted.
    Ops,
}

#[derive(Clone, Debug, Default)]
/// The settings, each off or unset by default.
pub struct Knobs {
    /// Size of the shared thread pool (`-threads`, `jaic::pool`); `None`: one per core.
    pub threads: Option<usize>,
    /// Threads parsing files ahead of the checker (`-parse_threads`); `None`: by core count.
    pub parse_threads: Option<usize>,
    /// Parse on the checking thread (`-serial_parse`).
    pub serial_parse: bool,
    /// `-profile`, `-profile_ops`.
    pub profile: Profile,
    /// `-profile_runs`: count the steps each top-level compile-time run executes and print the
    /// costliest (`interp/profile.rs`).
    pub run_costs: bool,
    /// `-coverage`: record the lines the interpreter runs (`interp/line_cover.rs`), naming the
    /// file they are written to after this program (the main file's name without `.jai`).
    pub coverage: Option<String>,
    /// `-dev_body_probe`: print which shared tables each body mutates (`sema/body_probe.rs`).
    pub body_probe: bool,
    /// `-dev_body_fifo`: lower queued bodies first-in-first-out.
    pub body_fifo: bool,
    /// `-dev_speculative_bodies`: check queued bodies speculatively first (`sema/speculative.rs`).
    pub speculative_bodies: bool,
    /// `-dev_no_sink`: leave local setup where it is written (`ir/sink.rs`); `-dev_no_flow`: turn off an interpreter pass (`interp/code.rs`).
    pub no_sink: bool,
    pub no_flow: bool,
    /// `-dev_dump_ops <procedure>`: print one procedure's interpreter ops.
    pub dump_ops: Option<String>,
}

static KNOBS: OnceLock<Knobs> = OnceLock::new();

/// Sets the switches for this process; `false` when they were already set (or read).
pub fn set(knobs: Knobs) -> bool {
    KNOBS.set(knobs).is_ok()
}

/// The switches in force.
pub fn get() -> &'static Knobs {
    KNOBS.get_or_init(Knobs::default)
}

/// `JAIC_SYM_SCRAMBLE=<seed>`: the interner leaves seeded gaps between the symbol numbers it hands
/// out, so output that follows symbol numbers rather than spellings changes with the seed
/// (`tools/differential/determinism.py --scramble`). Read once, and only when a new spelling is met.
pub fn sym_scramble() -> Option<u64> {
    static SEED: OnceLock<Option<u64>> = OnceLock::new();
    *SEED.get_or_init(|| scramble_seed(&jacket_config::env::SYM_SCRAMBLE))
}

/// `JAIC_ID_SCRAMBLE=<seed>`: the same for `AstId`s, consulted once per block of ids.
pub fn id_scramble() -> Option<u64> {
    static SEED: OnceLock<Option<u64>> = OnceLock::new();
    *SEED.get_or_init(|| scramble_seed(&jacket_config::env::ID_SCRAMBLE))
}

/// `JAIC_TYPE_SCRAMBLE=<seed>`: the type table leaves seeded gaps between the ids of the types it
/// interns (`jaic::types::Types`), so output that follows type ids rather than types changes
/// with the seed.
pub fn type_scramble() -> Option<u64> {
    static SEED: OnceLock<Option<u64>> = OnceLock::new();
    *SEED.get_or_init(|| scramble_seed(&jacket_config::env::TYPE_SCRAMBLE))
}

/// `JAIC_PROC_SCRAMBLE=<seed>`: the compiler leaves seeded gaps between the ids of the procedures
/// it records (`jaic::sema::ProcState`), so output that follows procedure ids rather than
/// procedures changes with the seed.
pub fn proc_scramble() -> Option<u64> {
    static SEED: OnceLock<Option<u64>> = OnceLock::new();
    *SEED.get_or_init(|| scramble_seed(&jacket_config::env::PROC_SCRAMBLE))
}

fn scramble_seed(var: &jacket_config::env::Var) -> Option<u64> {
    var.get()?.trim().parse().ok()
}

/// A gap below `limit` for position `at` under `seed` (splitmix64).
pub fn scramble_gap(seed: u64, at: u64, limit: u32) -> u32 {
    let mut z = seed ^ at.wrapping_mul(0x9e37_79b9_7f4a_7c15);

    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) % u64::from(limit)) as u32
}
