//! The error for a program that has nothing to start with.
use std::path::Path;
use std::process::ExitCode;

use jaic::build::{BuildSettings, OutputType};
use jaic::sema::Compiler;
use jaic_cli_args::options::NO_MAIN_STATUS;

use super::parse::{print_error, shown};

/// The error for a program with no usable `main`, or `None` when it has one or its output is
/// not an executable. `created` is how many workspaces the file's compile-time code made: a file
/// with no `main` that made one is a build file that forgot to turn its own output off.
pub(super) fn missing_main(
    compiler: &Compiler,
    path: &Path,
    settings: &BuildSettings,
    created: usize,
) -> Option<ExitCode> {
    if settings.output_type != OutputType::Executable || !compiler.misses_main() {
        return None;
    }

    let file = shown(path);
    let help = if let Some(private) = compiler.private_main() {
        format!(
            "`main` in `{}` is private to its file (`#scope_file`): declare it before `#scope_file` or after `#scope_export`",
            match &compiler.src.sources.get(private).path {
                jaic::source::SourcePath::File(path) => shown(path),
                generated @ jaic::source::SourcePath::Virtual(_) => generated.to_string(),
            }
        )
    } else if created > 0 {
        format!(
            "`{file}` built another workspace, so it is a build file: add \
             `set_build_options_dc(.{{do_output = false}});` to its `#run` so it writes no program of its own"
        )
    } else {
        format!(
            "add `main :: () {{ ... }}` as the program's starting point, or use `{}` to only check the code",
            jacket_config::driver::Driver::current().check(&file)
        )
    };

    print_error(&format!(
        "`{file}` has no `main` procedure, so there is no program to write\nhelp: {help}"
    ));
    Some(ExitCode::from(NO_MAIN_STATUS))
}
