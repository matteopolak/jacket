//! Counts of repeated front-end work, for `-timings_raw` and for tests that must not depend on
//! wall time. Each count is the same on every run of the same program.

use std::sync::atomic::{AtomicU64, Ordering};

/// A count of one kind of front-end work.
pub struct Counter(AtomicU64);

impl Counter {
    const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    /// Count one more.
    pub fn bump(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    /// Count `n` more.
    pub fn add(&self, n: u64) {
        self.0.fetch_add(n, Ordering::Relaxed);
    }

    /// The count so far.
    pub fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

/// Times a pending top-level item (`#if`, `#insert`, a generated declaration) was expanded,
/// first attempts and retries alike.
pub static PENDING_EXPANSIONS: Counter = Counter::new();

/// Times the type table was rebuilt.
pub static TYPE_TABLE_PASSES: Counter = Counter::new();

/// Struct layouts begun, finished or not: one that fails and is asked for again counts each time.
pub static STRUCT_LAYOUTS: Counter = Counter::new();

/// Editor facts gone past to take back those of a body or another unit that is checked again.
pub static FACTS_PASSED: Counter = Counter::new();

/// Struct layouts that failed.
pub static STRUCT_LAYOUT_FAILURES: Counter = Counter::new();

/// Times a waiting conditional was tested for being a plain `#if` to decide ahead of ordinary expansion.
pub static PLAIN_IF_CHECKS: Counter = Counter::new();

/// Overload candidates matched against a call's arguments, whether they accepted them or not.
pub static OVERLOAD_CANDIDATES: Counter = Counter::new();

/// Entities already declared under a name that a new declaration of it was compared with.
pub static REDECLARATION_ENTRIES: Counter = Counter::new();
/// Procedures of a file looked at for a variant of one with an unused parameter.
pub static VARIANT_PROBES: Counter = Counter::new();
/// Declarations of a name looked at to tell whether a procedure with parameters is overloaded.
pub static SHARED_NAME_PROBES: Counter = Counter::new();
/// Answers worked out for a whole large overload set, first ones and later ones alike.
pub static LARGE_SET_ANSWERS: Counter = Counter::new();
/// Tokens and directives looked at to tell whether a block holds an `#insert`.
pub static INSERT_PROBES: Counter = Counter::new();
/// Tokens a lint looked through for the uses of a name.
pub static NAME_PROBES: Counter = Counter::new();
/// Times the standard library's index was asked for to suggest an import.
pub static STDLIB_INDEX_READS: Counter = Counter::new();

/// Procedures a call with a string literal looked at for an `@Interpolates` note.
pub static INTERPOLATION_PROBES: Counter = Counter::new();

/// Finished items of a scope's pending list that an expansion went over, each time it did.
pub static PENDING_ITEMS_PASSED: Counter = Counter::new();

/// Host twins built: a cross build needs one, however many `#run`s it makes.
pub static HOST_TWINS_BUILT: Counter = Counter::new();

/// Source file paths copied into a program's `file_paths` table.
pub static FILE_PATH_COPIES: Counter = Counter::new();

/// Files lexed and parsed to read the suppression comments that apply to a warning.
pub static SUPPRESSION_TABLES: Counter = Counter::new();

/// Types and procedures a unit cache recording named from their declarations, not from what was
/// found for them earlier in the compile.
pub static CACHE_NAMES_MADE: Counter = Counter::new();

/// Names in a scope looked at to find the declaration of a type for the unit cache.
pub static CACHE_NAME_SCANS: Counter = Counter::new();

/// Records of the compiler's messages (syntax nodes, declarations, types) built in the memory of a
/// build program.
pub static MESSAGE_RECORDS: Counter = Counter::new();

/// Elements of tables of integer literals written as bytes, without checking each as an
/// expression.
pub static LITERAL_TABLE_ELEMENTS: Counter = Counter::new();

/// Fault-safe copies of program memory the interpreter made: each is a system call.
pub static PROBE_COPIES: Counter = Counter::new();

/// `jaic-stat: <name> <count>` lines' contents, in the order they print.
pub fn all() -> [(&'static str, u64); 24] {
    [
        ("pending-expansions", PENDING_EXPANSIONS.get()),
        ("type-table-passes", TYPE_TABLE_PASSES.get()),
        ("struct-layouts", STRUCT_LAYOUTS.get()),
        ("struct-layout-failures", STRUCT_LAYOUT_FAILURES.get()),
        ("plain-if-checks", PLAIN_IF_CHECKS.get()),
        ("overload-candidates", OVERLOAD_CANDIDATES.get()),
        ("redeclaration-entries", REDECLARATION_ENTRIES.get()),
        ("variant-probes", VARIANT_PROBES.get()),
        ("shared-name-probes", SHARED_NAME_PROBES.get()),
        ("large-set-answers", LARGE_SET_ANSWERS.get()),
        ("insert-probes", INSERT_PROBES.get()),
        ("stdlib-index-reads", STDLIB_INDEX_READS.get()),
        ("tree-nodes-visited", crate::ast::walk::visited()),
        ("interpolation-probes", INTERPOLATION_PROBES.get()),
        ("pending-items-passed", PENDING_ITEMS_PASSED.get()),
        ("file-path-copies", FILE_PATH_COPIES.get()),
        ("host-twins-built", HOST_TWINS_BUILT.get()),
        ("suppression-tables", SUPPRESSION_TABLES.get()),
        ("cache-names-made", CACHE_NAMES_MADE.get()),
        ("cache-name-scans", CACHE_NAME_SCANS.get()),
        ("lexed-bytes", crate::lexer::lexed_bytes()),
        ("message-records", MESSAGE_RECORDS.get()),
        ("literal-table-elements", LITERAL_TABLE_ELEMENTS.get()),
        ("probe-copies", PROBE_COPIES.get()),
    ]
}
