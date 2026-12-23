//! Optimisation levels, code generation options and sanitizer selection.
use std::path::PathBuf;

use jaic::target::Target as BuildTarget;

/// Optimization pipeline selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum OptLevel {
    /// No optimization.
    #[default]
    O0,
    /// `default<O1>`.
    O1,
    /// jaic's own `default<O2>` (`o2.pipeline`).
    O2,
    /// `default<O3>`.
    O3,
    /// `default<O2>` tuned for size (`.OS`).
    Os,
    /// Smaller still (`.OZ`).
    Oz,
}

impl OptLevel {
    /// New-pass-manager pipeline string, `None` when no optimization runs. LLVM has no `default<Os>`
    /// or `default<Oz>` any more: the size levels run `default<O2>` over functions marked
    /// [`Self::size_attributes`].
    pub fn pipeline(self) -> Option<&'static str> {
        match self {
            OptLevel::O0 => None,
            OptLevel::O1 => Some("default<O1>"),
            OptLevel::O2 => Some(o2_pipeline()),
            OptLevel::Os | OptLevel::Oz => Some("default<O2>"),
            OptLevel::O3 => Some("default<O3>"),
        }
    }

    /// The function attributes that make `default<O2>` favour size: `optsize` for `Os`, with
    /// `minsize` for `Oz`.
    pub fn size_attributes(self) -> &'static [&'static str] {
        match self {
            OptLevel::Os => &["optsize"],
            OptLevel::Oz => &["optsize", "minsize"],
            _ => &[],
        }
    }
}

/// jaic's `-O2` pass list: `default<O2>` without the passes that gain nothing on the benchmarks.
fn o2_pipeline() -> &'static str {
    static LIST: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        include_str!("o2.pipeline")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect()
    });

    &LIST
}

/// What code generation is asked to build.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The optimization pipeline for the IR.
    pub opt_level: OptLevel,
    /// What to build for; `None` selects the host.
    pub target: Option<BuildTarget>,
    /// Also write the textual LLVM IR (before optimization) to this path.
    pub emit_ir: Option<PathBuf>,
    /// Emit native debug information (DWARF; see `docs/targets/debug-info.md`).
    pub debug_info: bool,
    /// Sanitizer instrumentation (`docs/targets/sanitizers.md`).
    pub sanitize: Sanitize,
    /// LLVM CPU name (`llvm_options.target_system_cpu`); `None`: the oldest CPU the triple runs
    /// on (`baseline_cpu`), `"native"`: the build machine's CPU and features.
    pub cpu: Option<String>,
    /// LLVM feature string (`llvm_options.target_system_features`, such as `+simd128`);
    /// `None`: the CPU's own. wasm always gets `+bulk-memory` added.
    pub features: Option<String>,
    /// What a metaprogram's `Build_Options` asked of code generation (`None`: jaic's default).
    pub codegen: Codegen,
    /// Where a backend that can keep compiled functions between builds keeps them.
    pub code_store: Option<CodeStore>,
    /// Where the objects of `Codegen::module_units` are kept between builds.
    pub object_cache: Option<ObjectCache>,
}

/// A folder LLVM's objects are kept in between builds, each by a key made from all of what it is
/// compiled from (`jaic-llvm`'s `object_cache.rs`).
///
/// The backend may be a library with an allocator of its own (`backend.rs`), so it is told where
/// the folder is and opens it itself; only the counts are shared.
#[derive(Clone, Debug)]
pub struct ObjectCache {
    pub root: PathBuf,
    /// Names the build of the code generator: a hash of the file it is in.
    pub build: u64,
    counts: std::sync::Arc<[std::sync::atomic::AtomicU64; 2]>,
}

impl ObjectCache {
    /// The objects the code generator `build` keeps under `root`.
    #[must_use]
    pub fn new(root: PathBuf, build: u64) -> ObjectCache {
        ObjectCache {
            root,
            build,
            counts: std::sync::Arc::default(),
        }
    }

    /// Notes that an object was found, or that it was not and is made.
    pub fn count(&self, found: bool) {
        self.counts[usize::from(!found)].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// How many objects were found and how many were made, since this cache was opened.
    #[must_use]
    pub fn counts(&self) -> (u64, u64) {
        let read = |i: usize| self.counts[i].load(std::sync::atomic::Ordering::Relaxed);

        (read(0), read(1))
    }
}

/// A place compiled functions are kept between builds, by a key the backend makes from
/// everything the function's code depends on. A function found under its key is used as it is.
#[derive(Clone)]
pub struct CodeStore {
    cache: std::sync::Arc<jaic::sema::unit_cache::UnitCache>,
    found: std::sync::Arc<std::sync::atomic::AtomicU64>,
    missed: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl CodeStore {
    /// The functions `cache` keeps.
    #[must_use]
    pub fn new(cache: std::sync::Arc<jaic::sema::unit_cache::UnitCache>) -> CodeStore {
        CodeStore {
            cache,
            found: std::sync::Arc::default(),
            missed: std::sync::Arc::default(),
        }
    }

    /// The bytes kept under `key`, if any.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        use std::sync::atomic::Ordering::Relaxed;

        let bytes = self.cache.code(key);

        if bytes.is_some() {
            &self.found
        } else {
            &self.missed
        }
        .fetch_add(1, Relaxed);
        bytes
    }

    /// Keeps `bytes` under `key`; they are written to the cache's files when it is flushed.
    pub fn put(&self, key: &str, bytes: &[u8]) {
        self.cache.put_code(key, bytes);
    }

    /// Writes the functions kept since the cache was last written.
    pub fn flush(&self) {
        self.cache.flush_disk();
    }

    /// How many functions were found and how many were not, since this store was made.
    #[must_use]
    pub fn counts(&self) -> (u64, u64) {
        use std::sync::atomic::Ordering::Relaxed;

        (self.found.load(Relaxed), self.missed.load(Relaxed))
    }
}

impl std::fmt::Debug for CodeStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CodeStore")
    }
}

/// Code generation choices from `Build_Options` and its `llvm_options`
/// (`docs/spec/modules/build-system.md`). Every `None` keeps jaic's default.
#[derive(Clone, Debug, Default)]
pub struct Codegen {
    /// `machine_code_optimization_setting`: the target machine's level, apart from the IR's.
    pub machine_level: Option<OptLevel>,
    /// `enable_loop_unrolling`, `enable_loop_vectorization`, `enable_slp_vectorization`,
    /// `merge_functions`: the optimization pipeline's switches.
    pub loop_unrolling: Option<bool>,
    /// `enable_loop_vectorization`.
    pub loop_vectorization: Option<bool>,
    /// `enable_slp_vectorization`.
    pub slp_vectorization: Option<bool>,
    /// `merge_functions`.
    pub merge_functions: Option<bool>,
    /// `function_sections`: every function in its own `.text.<name>` section, on ELF targets
    /// (other object formats ignore it).
    pub function_sections: Option<bool>,
    /// `disable_inlining`: every function not marked `inline` gets `noinline`.
    pub disable_inlining: Option<bool>,
    /// `enable_tail_calls = false`: `"disable-tail-calls"` on every function.
    pub tail_calls: Option<bool>,
    /// `enable_split_modules`: `Some(false)` keeps unoptimized codegen in one module.
    pub split_modules: Option<bool>,
    /// `-no_split`: one codegen unit at every optimization level, with machine code generation
    /// unsplit as well (what `-codegen_units 1` does).
    pub single_unit: bool,
    /// `-codegen_units N` (`[experimental] codegen_units`): exactly this many code modules.
    pub units: Option<usize>,
    /// `units` holds for the builds LLVM writes and says nothing of the others (`-dev_llvm_units`).
    pub units_of_llvm: bool,
    /// `-module_units`: an optimized build is divided by source folder and not by size, so an edit
    /// changes few of the modules (`jaic-llvm`'s `module_units.rs`).
    pub module_units: bool,
    /// `-dev_split_units N`: split an optimized module into this many objects however small it
    /// is (tests force a split of programs far below the threshold).
    pub split_units: Option<usize>,
    /// `-dev_verify_ir`: `Some(true)` runs the LLVM verifier on each module (a release jaic skips
    /// it otherwise), `Some(false)` skips it even in a debug jaic.
    pub verify_ir: Option<bool>,
    /// `-dev_o0_passes <pipeline>`: an LLVM pass pipeline to run on unoptimized builds.
    pub o0_passes: Option<String>,
    /// `enable_frame_pointers`: `Some(true)` keeps a frame record in every function,
    /// `Some(false)` in none (Apple targets keep their ABI's frame records regardless).
    pub frame_pointers: Option<bool>,
    /// `disable_redzone`: `noredzone` on every function.
    pub no_red_zone: bool,
    /// `output_llvm_ir`, `output_bitcode` (after optimization) and the `_before_optimizations`
    /// variants: where to write them.
    pub ir_after: Option<PathBuf>,
    /// Where to write the bitcode after optimization (`output_bitcode`).
    pub bitcode_after: Option<PathBuf>,
    /// Where to write the bitcode before optimization (`output_bitcode_before_optimizations`).
    pub bitcode_before: Option<PathBuf>,
    /// `minimum_os_version` for a macOS target, as `major.minor` (the triple's version).
    pub macos_version: Option<String>,
}

/// Which sanitizers instrument a native build. [`link`] links the runtime they call.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sanitize {
    /// `AddressSanitizer`: heap, stack and global out-of-bounds, use-after-free, use-after-return.
    pub address: bool,
    /// The `UBSan` checks that exist at the LLVM IR level and match Jai semantics: accesses
    /// outside an object of known size (`bounds-checking`, Clang's `local-bounds`).
    pub undefined: bool,
    /// `SanitizerCoverage` `trace-pc-guard` and `pc-table` for line and function coverage; the
    /// link adds `runtime/coverage.c`, which writes the blocks that ran at exit
    /// (`tools/coverage/report.py`).
    pub coverage: bool,
    /// Coverage instrumentation for libFuzzer (`SanitizerCoverage`: inline 8-bit counters, a PC
    /// table and comparison tracing). [`link`] adds libFuzzer without its `main`, so the program
    /// starts the engine itself with `LLVMFuzzerRunDriver`.
    pub fuzzer: bool,
}

impl Sanitize {
    /// Whether any sanitizer is on.
    pub fn any(self) -> bool {
        self.address || self.undefined || self.coverage || self.fuzzer
    }

    /// Parse a `-sanitize` value: a comma-separated list of `address`, `undefined` and `fuzzer`.
    pub fn parse(list: &str) -> Result<Sanitize, String> {
        let mut sanitize = Sanitize::default();

        for name in list.split(',') {
            match name.trim() {
                "address" => sanitize.address = true,
                "undefined" => sanitize.undefined = true,
                "coverage" => sanitize.coverage = true,
                "fuzzer" => sanitize.fuzzer = true,
                other => {
                    return Err(format!(
                        "unknown sanitizer `{other}`\nhelp: `-sanitize` takes address, undefined, fuzzer or a list: `-sanitize address,fuzzer`"
                    ));
                }
            }
        }

        Ok(sanitize)
    }

    /// The Clang driver's `-fsanitize=` value; the driver then links the matching runtime.
    pub fn driver_flag(self) -> Option<String> {
        // `fuzzer-no-link`: the instrumentation flags only. libFuzzer's own `main` would clash
        // with the program's; `fuzzer_runtime` names the engine archive without it.
        let names: Vec<&str> = [
            (self.address, "address"),
            (self.undefined, "undefined"),
            (self.fuzzer, "fuzzer-no-link"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        (!names.is_empty()).then(|| format!("-fsanitize={}", names.join(",")))
    }

    /// Passes appended to the optimization pipeline, where Clang runs its sanitizer passes.
    /// The bounds checks come first so that `ASan` does not instrument them.
    pub fn passes(self, opt_level: OptLevel) -> Vec<&'static str> {
        let mut passes = Vec::new();

        if self.undefined {
            // `rt-abort`: report through the UBSan runtime, then stop the program. The check
            // needs to see which object a pointer came from; unoptimized code keeps every
            // value in a stack slot, so promote those first (`sroa`) or it finds almost none.
            passes.push(if opt_level == OptLevel::O0 {
                "function(sroa,bounds-checking<rt-abort>)"
            } else {
                "function(bounds-checking<rt-abort>)"
            });
        }

        if self.address {
            passes.push("asan");
        }

        if self.coverage || self.fuzzer {
            // Last, as Clang does: the pass numbers the blocks that are left (and, for the
            // fuzzer, after the other sanitizers so their checks are not instrumented).
            passes.push(SANCOV_PASS);
        }

        passes
    }
}

/// The `SanitizerCoverage` pass of `-coverage` and `-sanitize fuzzer` builds (options: [`set_coverage_options`]).
/// The fuzzer's counters and PC table are also what a coverage report reads; its traced
/// comparisons let libFuzzer solve `if x == 0x1234` style branches.
pub const SANCOV_PASS: &str = "sancov-module";

/// The macOS version objects are built for: `explicit` (`minimum_os_version`), else
/// `MACOSX_DEPLOYMENT_TARGET`, else 11.0, the first arm64 macOS. The host triple's Darwin kernel
/// version would map to a newer macOS than the SDK the linker targets (a warning per link).
pub fn macos_deployment_target(explicit: Option<&str>) -> String {
    explicit
        .map(str::to_string)
        .or_else(|| jacket_config::env::MACOSX_DEPLOYMENT_TARGET.get())
        .unwrap_or_else(|| "11.0".into())
}
