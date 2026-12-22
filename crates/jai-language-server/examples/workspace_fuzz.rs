//! Seeded workspace sessions: a multi-program workspace is opened, edited, saved, reverted,
//! extended and restarted, and the work the server does for each step is checked; see
//! `tools/lsp/compare.py`.
//!
//! ```text
//! cargo run --release -p jai-language-server --example workspace_fuzz -- \
//!     [--seeds A..B] [--steps N] [--fresh-every N] [--workers] [--untrusted] [--verbose] \
//!     (--generated | --dir DIR [--only a,b,c] [--known])
//! ```
//!
//! `--generated` makes a small workspace per seed (programs that `#load` shared files and `#import`
//! modules); `--dir` copies a folder (`examples`, or a project of `corpus/upstream`, which is
//! read-only here: the session works on a copy and runs no compile-time code with `--untrusted`).
//! Failures print the check, the step and the steps before it; the exit status is 1 when there are
//! any.
#[path = "support/typing_files.rs"]
#[allow(dead_code)]
mod typing_files;
#[path = "support/workspace_session.rs"]
mod workspace_session;

use std::collections::BTreeSet;
use std::path::PathBuf;

use workspace_session::{Config, Script, Seeded, Source};

/// The three slow cases the checker is known to catch, on a copy of `examples` (give
/// `--dir examples --only imageview,basics,sum,threads,files --known`): a one-word edit of
/// `imageview/main.jai`, a save of the stdlib file the fewest programs read, a restart.
const KNOWN: &[Script] = &[
    Script::Replace("imageview/main.jai", "app: Viewer", "app: View"),
    Script::Replace("imageview/main.jai", "app: View;", "app: Viewer;"),
    Script::Save("imageview/main.jai"),
    Script::RarestStdlibFile,
    Script::Restart,
];

fn main() {
    // Match jailsp's compiler thread; the parser's depth budget needs a large stack.
    let code = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(run)
        .expect("spawn")
        .join()
        .expect("workspace_fuzz panicked");

    std::process::exit(code);
}

fn run() -> i32 {
    let mut seeds = 0..2u64;
    let mut config = Config::default();
    let mut dir = None::<PathBuf>;
    let mut only = None::<BTreeSet<String>>;
    let mut generated = false;
    let mut known = false;
    let mut stdlib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));

        match arg.as_str() {
            "--seeds" => {
                let range = value();
                let (a, b) = range.split_once("..").expect("--seeds A..B");

                seeds = a.parse().expect("seed")..b.parse().expect("seed");
            }
            "--steps" => config.steps = value().parse().expect("count"),
            "--fresh-every" => config.fresh_every = value().parse().expect("count"),
            "--latency-every" => config.latency_every = value().parse().expect("count"),
            "--stdlib" => stdlib = PathBuf::from(value()),
            "--dir" => dir = Some(PathBuf::from(value())),
            "--only" => only = Some(value().split(',').map(str::to_string).collect()),
            "--generated" => generated = true,
            "--known" => {
                known = true;
                config.max_failures = 20;
            }
            "--no-scope" => config.scope = false,
            "--workers" => config.workers = true,
            "--untrusted" => config.trusted = false,
            "--verbose" => config.verbose = true,
            _ => panic!("unknown argument {arg}"),
        }
    }

    let stdlib = workspace_session::stdlib_copy(
        &jaic::paths::canonicalize_or_absolute(&stdlib).expect("stdlib directory"),
    );
    let mut failed = false;

    for seed in seeds {
        let work = std::env::temp_dir().join(format!("jaic-wsfuzz-{}-{seed}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        let mut choices = Seeded(seed);

        if generated {
            workspace_session::generate(&work, 3 + seed as usize % 4, 3, 2, &mut choices);
        } else if let Some(dir) = &dir {
            workspace_session::files::copy_tree(dir, &work, only.as_ref());
        } else {
            panic!("give --generated or --dir");
        }

        let source = Source {
            copy_of: work.clone(),
            stdlib: stdlib.clone(),
        };
        let report = if known {
            workspace_session::run_script(&source, &config, choices, KNOWN)
        } else {
            workspace_session::run(&source, &config, choices)
        };

        println!("seed {seed}: {}", report.summary());

        for failure in &report.failures {
            println!("seed {seed} FAILED {failure}");
            failed = true;
        }

        let _ = std::fs::remove_dir_all(&work);
    }

    i32::from(failed)
}
