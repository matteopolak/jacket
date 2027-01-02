//! `jacket debug --test`: the one selected test is built as `jacket test` builds it, and how to
//! run it is written down for the debugger instead of running it.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::json;

use super::build::{self, Built, Toolchain};
use super::discover::Root;
use super::stages::Prepared;
use super::{Case, Kind, Settings, fail};
use crate::cli::TestArgs;

/// The file of the folder that says how to run the test.
pub(crate) const DESCRIPTION: &str = "debug-test.json";

/// Why a run with these options has no program of this machine to debug.
pub(super) fn refused(args: &TestArgs, prep: &Prepared) -> Option<&'static str> {
    if args.interp {
        Some("`--interp` builds no program to debug")
    } else if args.check_only || args.list {
        Some("`--check-only` and `--list` run no test to debug")
    } else if args.coverage {
        Some("a test is debugged without `--coverage`")
    } else if prep.cross || !prep.toolchain.runner.is_empty() || prep.toolchain.os == "wasm" {
        Some("only a test of this machine, started without a runner, can be debugged")
    } else {
        None
    }
}

pub(super) fn describe(
    dir: &Path,
    selected: &[Case],
    roots: &[Root],
    built: &[Option<Built>],
    root_flags: &[Vec<String>],
    toolchain: &Toolchain,
    settings: &Settings,
) -> ExitCode {
    let [case] = selected else {
        let names: Vec<&str> = selected.iter().map(|case| case.name.as_str()).collect();

        return fail(format!(
            "one test is debugged at a time, and these are selected: {}\nhelp: give its name with `--exact`",
            names.join(", ")
        ));
    };
    let Some(built) = built[case.root]
        .as_ref()
        .filter(|_| case.kind == Kind::Test)
    else {
        return fail(format!(
            "`{}` is not a unit test: only a `@Test` procedure can be debugged",
            case.name
        ));
    };
    let temp: PathBuf = dir.join("temp");

    for i in 0..case.run_as.len() {
        if let Err(error) = std::fs::create_dir_all(temp.join(i.to_string())) {
            return fail(format!("cannot create {}: {error}", temp.display()));
        }
    }

    let mut invocation = build::invocation(
        built,
        &root_flags[case.root],
        toolchain,
        &case.run_as,
        &temp,
        &roots[case.root].dir,
        &build::RunFlags {
            seed: settings.seed,
            accept: settings.accept,
        },
    );

    // A person reads this run, so it reports to one instead of writing jacket's records.
    for argument in &mut invocation.args {
        if argument == "--run" {
            *argument = "--only".into();
        }
    }

    invocation.env.push((
        jacket_config::env::NEEDS.name.into(),
        settings.needs.join(","),
    ));

    let env: serde_json::Map<String, serde_json::Value> = invocation
        .env
        .into_iter()
        .map(|(name, value)| (name, value.into()))
        .collect();
    let description = json!({
        "program": invocation.program.to_str(),
        "args": invocation.args,
        "cwd": invocation.cwd.to_str(),
        "env": env,
    });

    match std::fs::write(dir.join(DESCRIPTION), description.to_string()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(format!("cannot write {}: {error}", dir.display())),
    }
}
