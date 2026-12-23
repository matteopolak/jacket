//! What each name of a code block is, from the type checker: the block's program is checked (no
//! code is generated or run) and every name the checker resolved takes the highlighter class of
//! what it names. A program with errors still gives the names the checker got to.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::ide::lint_compile::{CheckLimits, LintCompile, LintSetup};
use jaic::ide::meta::IdeClass;
use jaic::ide::{IdeFacts, IdeRoot};
use jaic::interp::SandboxHost;
use jaic::project::ProgramInputs;
use jaic::sema::{NativeFs, Options, ProgramSource, SharedFs};
use jaic::shared::Shared;
use jaic_cli_args::shared::SharedFlags;

use super::example_check::Role;

#[cfg(test)]
#[path = "semantic_tests.rs"]
mod tests;

/// Checking needs a large stack, as `jaic` itself runs on.
const STACK: usize = 1 << 30;

/// Where the programs find their modules: the library's import folders, then the standard
/// library.
pub(super) struct Checker {
    pub stdlib: PathBuf,
    /// The folders the blocks' imports search: import folders, packages' own and libraries'
    /// builds.
    pub roots: SharedFlags,
}

/// The highlighter class of a name the checker resolved: `v` a variable, parameter or constant,
/// `f` a procedure or macro, `t` a type, `m` a module, `p` a field, `e` an enum member. The same
/// classes the language server's semantic token types give (`ROLES` in `editor-lsp.mjs`).
pub(super) fn class(of: IdeClass) -> &'static str {
    match of {
        IdeClass::Variable | IdeClass::Constant => "v",
        IdeClass::Function | IdeClass::Macro => "f",
        IdeClass::Type => "t",
        IdeClass::Module => "m",
        IdeClass::Field => "p",
        IdeClass::EnumMember => "e",
    }
}

/// The program checked for a block of code that is not a whole program as written, and where
/// each of its lines is in the block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Checked {
    pub text: String,
    /// For each line of the program: the block's line it shows, and how many characters the
    /// program's line starts later than the block's (negative when it starts earlier). `None`
    /// for a line the program adds.
    origin: Vec<Option<(u32, i64)>>,
}

impl Checked {
    /// A block that is the whole program.
    pub(super) fn whole(code: &str) -> Checked {
        let lines = code.split('\n').count();

        Checked {
            text: code.to_owned(),
            origin: (0..lines).map(|n| Some((n as u32, 0))).collect(),
        }
    }

    /// `text`, whose line `n` shows the block's line `from[n]` (from zero), if any. The shift of
    /// each line is found from the two texts: the program's line ends with the block's, or is
    /// the block's without its indentation.
    pub(super) fn placed(text: String, code: &str, from: &[Option<usize>]) -> Checked {
        let shown: Vec<&str> = code.split('\n').collect();
        let origin = text
            .split('\n')
            .zip(from.iter().copied().chain(std::iter::repeat(None)))
            .map(|(line, from)| {
                let at = from?;
                let source = *shown.get(at)?;
                let chars = |s: &str| s.chars().count() as i64;

                (line.ends_with(source) || source.trim_start() == line)
                    .then(|| (at as u32, chars(line) - chars(source)))
            })
            .collect();

        Checked {
            text,
            origin,
        }
    }

    /// A piece of a program, checked as `jacket test` runs an example that has no `main`: its
    /// `#import` and `#load` lines first, then the rest as the body of `main`, with `Basic`
    /// imported. A block with a `main` is checked as written, with `Basic` imported.
    pub(super) fn fragment(code: &str) -> Checked {
        let code = code.trim_end();
        let mut text = String::new();
        let mut from = Vec::new();
        let mut push = |line: &str, at: Option<usize>| {
            text.push_str(line);
            text.push('\n');
            from.push(at);
        };
        let imports_basic = code.lines().any(|l| {
            let l = l.trim();
            l.starts_with("#import") && l.contains("\"Basic\"")
        });

        if !imports_basic {
            push("#import \"Basic\";", None);
        }

        let header = |l: &str| {
            let t = l.trim_start();
            t.starts_with("#import") || t.starts_with("#load")
        };

        if crate::test::doctest::has_main(code) {
            for (n, line) in code.split('\n').enumerate() {
                push(line, Some(n));
            }
        } else {
            for (n, line) in code.split('\n').enumerate().filter(|(_, l)| header(l)) {
                push(line.trim_start(), Some(n));
            }

            push("main :: () {", None);

            for (n, line) in code.split('\n').enumerate().filter(|(_, l)| !header(l)) {
                push(&format!("    {line}"), Some(n));
            }

            push("}", None);
        }

        Checked::placed(text, code, &from)
    }

    /// `roles` of the program, as `(line, character, class)` of the block's text; names on
    /// lines the program added are left out.
    pub(super) fn shown<'a>(&self, roles: &'a [Role]) -> Vec<(u32, u32, &'a str)> {
        roles
            .iter()
            .filter_map(|r| {
                let (line, shift) = (*self.origin.get(r.0 as usize)?)?;
                let character = u32::try_from(i64::from(r.1) - shift).ok()?;

                Some((line, character, r.3.as_str()))
            })
            .collect()
    }
}

/// How many programs are checked as the modules of one program: the standard library is checked
/// once for all of them.
const BATCH: usize = 24;

/// The procedure a doc-comment example's program runs it in (`doctest::generate_module`).
const DOC_EXAMPLE: &str = "__jacket_doc_example";

impl Checker {
    /// The names of each program, in order, as `(line, character, length, class)` with lines
    /// and characters counted from zero. Each program is checked once however often it appears,
    /// as a module of a program that imports a batch of them (the way `jacket test` checks doc
    /// examples together), on every core. A program the batch did not get to read is checked on
    /// its own.
    pub(super) fn roles(&self, programs: &[String]) -> Vec<Vec<Role>> {
        let mut unique: Vec<&str> = programs.iter().map(String::as_str).collect();

        unique.sort_unstable();
        unique.dedup();
        let threads = crate::parallel::threads();
        // The library is parsed once for all of them.
        let parses = jaic::parser::SharedParseReuse::default();
        let mut found: Vec<Option<Vec<Role>>> = match Scratch::new(&unique) {
            Ok(scratch) => {
                let batches: Vec<&[(PathBuf, &str)]> = scratch.files.chunks(BATCH).collect();

                crate::parallel::map(&batches, threads, |_, batch| {
                    on_big_stack(|| self.batch(&scratch.dir, batch, &parses))
                        .unwrap_or_else(|| vec![None; batch.len()])
                })
                .into_iter()
                .flatten()
                .collect()
            }
            Err(_) => vec![None; unique.len()],
        };
        let missing: Vec<usize> = (0..unique.len()).filter(|&n| found[n].is_none()).collect();
        let alone = crate::parallel::map(&missing, threads, |_, &n| {
            on_big_stack(|| self.alone(unique[n], &parses)).flatten()
        });

        for (n, roles) in missing.into_iter().zip(alone) {
            found[n] = roles;
        }

        let found: Vec<Vec<Role>> = found.into_iter().map(Option::unwrap_or_default).collect();
        let by_text: jaic::fxhash::HashMap<&str, &Vec<Role>> =
            unique.iter().copied().zip(found.iter()).collect();

        programs
            .iter()
            .map(|p| by_text.get(p.as_str()).map_or_default(|r| (*r).clone()))
            .collect()
    }

    /// A compile for checking, recording what it finds in the files `roots` names.
    fn start(&self, roots: Vec<IdeRoot>, parses: &jaic::parser::SharedParseReuse) -> LintCompile {
        let fs: SharedFs = Arc::new(NativeFs);
        let mut inputs = ProgramInputs {
            configured: Vec::new(),
            extra: Vec::new(),
            packages: Vec::new(),
            bindings: jacket_config::bindings::Roots::default(),
            stdlib: self.stdlib.clone(),
        };

        self.roots.add_roots(&mut inputs);
        let mut options = Options::for_program(&*fs, Path::new("main.jai"), &inputs);

        // Only the blocks' own names are asked about.
        options.defer_library_bodies = true;
        let host = Shared::new(SandboxHost::with_files(fs.clone(), ""));
        let mut started = LintCompile::start(LintSetup {
            fs,
            options,
            host,
            observer: None,
            report: Box::new(|_, _| {}),
            // A documentation build must not depend on how fast the machine is.
            limits: CheckLimits::new(CheckLimits::DEFAULT_EVAL_STEPS, 0.0),
        });

        started.compiler.ed.record(IdeFacts::new(roots));
        started.compiler.ed.parse_reuse = Some((parses.clone(), parses.begin()));
        started
    }

    /// The names of the programs `files` (written in `dir`), checked as the modules of one
    /// program; `None` for one the compile did not read. An error stops the compile, not the
    /// names it resolved: the bodies it did not reach are checked after.
    fn batch(
        &self,
        dir: &Path,
        files: &[(PathBuf, &str)],
        parses: &jaic::parser::SharedParseReuse,
    ) -> Vec<Option<Vec<Role>>> {
        let mut started = self.start(vec![IdeRoot::under(dir)], parses);
        let compiler = &mut started.compiler;
        // Each module's entry is used, so its body is checked as the program's would be.
        let mut root = String::from("main :: () {\n");

        for (n, (_, text)) in files.iter().enumerate() {
            let entry = if text.contains(DOC_EXAMPLE) {
                DOC_EXAMPLE
            } else {
                "main"
            };

            root.push_str(&format!("    _{n} := __jacket_block_{n}.{entry};\n"));
        }

        root.push_str("}\n");

        for (n, (path, _)) in files.iter().enumerate() {
            root.push_str(&format!(
                "__jacket_block_{n} :: #import,file \"{}\";\n",
                jacket_config::to_slash(&path.to_string_lossy())
            ));
        }

        let _ = compiler.compile_sources(&[ProgramSource::String(root)]);
        let _ = compiler.ide_check_all();

        files
            .iter()
            .map(|(path, text)| {
                let file = (0..compiler.src.sources.len() as u32)
                    .map(jaic::source::FileId)
                    .find(|&f| compiler.src.sources.get(f).path.as_file() == Some(path))?;

                Some(names(compiler, file, text))
            })
            .collect()
    }

    /// The names of one program checked on its own.
    fn alone(&self, text: &str, parses: &jaic::parser::SharedParseReuse) -> Option<Vec<Role>> {
        let mut started = self.start(vec![IdeRoot::Virtual], parses);
        let compiler = &mut started.compiler;
        let _ = compiler.compile_sources(&[ProgramSource::String(text.to_owned())]);
        let _ = compiler.ide_check_all();
        let file = (0..compiler.src.sources.len() as u32)
            .map(jaic::source::FileId)
            .find(|&f| {
                let source = compiler.src.sources.get(f);

                source.path.as_file().is_none() && source.text.as_ref() == text
            })?;

        Some(names(compiler, file, text))
    }
}

/// `task` on a thread with the stack the compiler needs; `None` when it panicked.
fn on_big_stack<R: Send>(task: impl FnOnce() -> R + Send) -> Option<R> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, task)
            .ok()
            .and_then(|worker| worker.join().ok())
    })
}

/// The names the check recorded in `file`, whose text is `text`.
fn names(compiler: &mut jaic::sema::Compiler, file: jaic::source::FileId, text: &str) -> Vec<Role> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let mut roles: Vec<Role> = compiler
        .ide_classes(file, 0..u32::MAX)
        .into_iter()
        .filter_map(|(span, of)| {
            let (start, end) = (span.start as usize, span.end as usize);
            let name = text.get(start..end)?;
            let line = starts.partition_point(|&s| s <= start) - 1;
            let character = text[starts[line]..start].chars().count();

            Some(Role(
                u32::try_from(line).ok()?,
                u32::try_from(character).ok()?,
                u32::try_from(name.chars().count()).ok()?,
                class(of).to_owned(),
            ))
        })
        .collect();

    roles.sort_by_key(|r| (r.0, r.1));
    roles.dedup_by_key(|r| (r.0, r.1));
    roles
}

/// The programs written as files of a folder of their own, removed when dropped.
struct Scratch<'a> {
    dir: PathBuf,
    files: Vec<(PathBuf, &'a str)>,
}

impl<'a> Scratch<'a> {
    fn new(programs: &[&'a str]) -> std::io::Result<Scratch<'a>> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("jacket-doc-names-{}-{nanos}", std::process::id()));

        std::fs::create_dir_all(&dir)?;
        // The compiler names files by their real path.
        let dir = jaic::canonicalize(&dir)?;
        let mut scratch = Scratch {
            dir,
            files: Vec::new(),
        };

        for (n, text) in programs.iter().enumerate() {
            let path = scratch.dir.join(format!("block-{n}.jai"));

            std::fs::write(&path, text)?;
            scratch.files.push((path, text));
        }

        Ok(scratch)
    }
}

impl Drop for Scratch<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
