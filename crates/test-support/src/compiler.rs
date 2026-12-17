//! Compile helpers over `jaic`, for tests that inspect what the compiler decided.
//!
//! Needs the `compiler` feature. Rendered errors spell paths with `/` on every host.

use std::path::Path;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;

pub mod bootstrap;

/// The host's options, for `cpu` when given (on the host's OS), with the runtime support module
/// off so tests see only their own source and, with [`bootstrap`], its prelude.
pub(crate) fn host_options(cpu: Option<TargetCpu>) -> Options {
    let mut options = Options::host();

    if let Some(cpu) = cpu {
        jaic::target::select_os_cpu(&mut options, None, Some(cpu));
    }

    options.runtime_support = false;
    options
}

/// A compiler with the runtime support module turned off, so tests see only their own source.
#[must_use]
pub fn bare_compiler() -> Compiler {
    bare_compiler_for(None)
}

fn bare_compiler_for(cpu: Option<TargetCpu>) -> Compiler {
    Compiler::new(host_options(cpu), Arc::new(VirtualFs::default()))
}

/// Compile `source` as one string program; the compiler is returned for inspection.
pub fn compile_source(source: &str) -> (Compiler, jaic::sema::Result<()>) {
    let mut c = bare_compiler();
    let result = c.compile_sources(&[ProgramSource::String(source.into())]);

    (c, result)
}

/// Compile `source` for `cpu`.
pub fn compile_for_cpu(cpu: TargetCpu, source: &str) -> (Compiler, jaic::sema::Result<()>) {
    let mut c = bare_compiler_for(Some(cpu));
    let result = c.compile_sources(&[ProgramSource::String(source.into())]);

    (c, result)
}

/// Compile `source` as one string program with the runtime support module off, and render any
/// error against the sources.
///
/// # Errors
/// The rendered diagnostic when the program does not compile.
pub fn compile_rendered(source: &str) -> Result<(), String> {
    let (compiler, result) = compile_source(source);

    result.map_err(|error| error.render(&compiler.src.sources).replace('\\', "/"))
}

/// Compile `source` as `/main.jai`, with any error rendered against the sources.
///
/// # Errors
/// The rendered diagnostic when the program does not compile.
pub fn compile_main_file(source: &str) -> Result<(), String> {
    let mut fs = VirtualFs::default();

    fs.insert("/main.jai", source.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .compile_program(Path::new("/main.jai"))
        .map_err(|error| error.render(&compiler.src.sources).replace('\\', "/"))
}

/// A rendered diagnostic with `/` in the paths that head its lines (`path:line:column: error`),
/// and after ` at ` in its notes, as on every other host. Backslashes in the source it quotes stay.
///
/// ```
/// let text = "\\modules\\M\\module.jai:2:23: error[x]: a\n    s := \"\\n\";";
///
/// assert_eq!(
///     test_support::compiler::slash_paths(text),
///     "/modules/M/module.jai:2:23: error[x]: a\n    s := \"\\n\";"
/// );
/// ```
#[must_use]
pub fn slash_paths(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            let (path, rest) = line.split_at(location_start(line).unwrap_or(0));

            format!("{}{}", path.replace('\\', "/"), slash_after_at(rest))
        })
        .collect()
}

/// `line` with the paths that follow ` at ` (`note: called from `f` at \main.jai:2`) spelled with `/`.
fn slash_after_at(line: &str) -> String {
    let mut parts = line.split(" at ");
    let mut out = parts.next().unwrap_or_default().to_string();

    for part in parts {
        let end = part.find(char::is_whitespace).unwrap_or(part.len());
        let (token, rest) = part.split_at(end);
        let is_location = token
            .rsplit_once(':')
            .is_some_and(|(_, line)| !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit()));

        out.push_str(" at ");
        out.push_str(&if is_location {
            token.replace('\\', "/")
        } else {
            token.to_string()
        });
        out.push_str(rest);
    }

    out
}

/// Where `:line:column: ` starts in `line`, the end of the path before it.
fn location_start(line: &str) -> Option<usize> {
    let digits =
        |text: &str| text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();

    line.match_indices(':').find_map(|(at, _)| {
        let rest = &line[at + 1..];
        let (first, rest) = rest.split_at(digits(rest));
        let rest = rest.strip_prefix(':')?;
        let (second, rest) = rest.split_at(digits(rest));

        (!first.is_empty() && !second.is_empty() && rest.starts_with(": ")).then_some(at)
    })
}

/// Compile the program `main` from an in-memory file system holding `files` (path, text), with
/// the runtime support module off. `tweak` sets any other option, such as `import_paths`; the
/// compiler is returned for inspection.
pub fn compile_virtual(
    files: &[(&str, &str)],
    main: &str,
    tweak: impl FnOnce(&mut Options),
) -> (Compiler, jaic::sema::Result<()>) {
    let mut fs = VirtualFs::default();

    for (path, text) in files {
        fs.insert(*path, text.as_bytes());
    }

    let mut options = Options::host();

    options.runtime_support = false;
    tweak(&mut options);
    let mut compiler = Compiler::new(options, Arc::new(fs));
    let result = compiler.compile_program(Path::new(main));

    (compiler, result)
}

/// [`compile_virtual`] with any error rendered against the sources.
///
/// # Errors
/// The rendered diagnostic when the program does not compile.
pub fn compile_virtual_rendered(
    files: &[(&str, &str)],
    main: &str,
    tweak: impl FnOnce(&mut Options),
) -> Result<(), String> {
    let (compiler, result) = compile_virtual(files, main, tweak);

    result.map_err(|error| error.render(&compiler.src.sources).replace('\\', "/"))
}

/// Compile `/main.jai` against library modules `modules` (name, text), each at
/// `/modules/<name>/module.jai`, which is also the import folder and the standard library
/// folder; the runtime support module is off.
///
/// # Errors
/// The diagnostic when the program does not compile.
pub fn compile_with_modules(
    main: &str,
    modules: &[(&str, &str)],
) -> Result<(), Box<jaic::diagnostics::Diagnostic>> {
    let paths: Vec<String> = modules
        .iter()
        .map(|(name, _)| format!("/modules/{name}/module.jai"))
        .collect();
    let mut files: Vec<(&str, &str)> = paths
        .iter()
        .zip(modules)
        .map(|(path, (_, source))| (path.as_str(), *source))
        .collect();

    files.push(("/main.jai", main));
    compile_virtual(&files, "/main.jai", |options| {
        options.import_paths = vec!["/modules".into()];
        options.preload_stdlib = Some("/modules".into());
    })
    .1
}

/// Compile `source` as one string program against the repository's standard library, with its
/// import folder and standard library folder set; the compiler is returned for inspection.
pub fn compile_with_stdlib(source: &str) -> (Compiler, jaic::sema::Result<()>) {
    let stdlib = crate::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&jaic::sema::NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Arc::new(jaic::sema::NativeFs));
    let result = compiler.compile_sources(&[ProgramSource::String(source.into())]);

    (compiler, result)
}

/// Compile `source` as one string program against the repository's standard library, preloading
/// its prelude module; any error is rendered against the sources.
///
/// # Errors
/// The rendered diagnostic when the program does not compile.
pub fn compile_with_prelude(source: &str) -> Result<(), String> {
    let root = crate::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![root.clone()];
    options.preload = Some(root.join("prelude/module.jai"));
    let mut compiler = Compiler::new(options, Arc::new(jaic::sema::NativeFs));

    compiler
        .compile_sources(&[ProgramSource::String(source.into())])
        .map_err(|error| error.render(&compiler.src.sources).replace('\\', "/"))
}
