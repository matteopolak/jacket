//! What a test expects of a program: it compiles, it is rejected, or it runs with some output.
//! Needs the `compiler` feature.
//!
//! [`Program`] describes the program. The call that ends the description states the expectation
//! and returns the matching result: [`Compiled`], [`Rejected`] or [`Ran`]. Every failed
//! expectation shows the sources, what was expected and what happened.
//!
//! ```
//! use test_support::expect::Program;
//!
//! Program::new("main :: () { x := 1; }").compiles();
//! Program::new("main :: () { x := y; }")
//!     .rejected()
//!     .says("unknown identifier `y`")
//!     .at("y;");
//! ```
//!
//! By default a program is one string, the host is the target and the file system holds only what
//! [`Program::file`] adds. The runtime support module is off, except with [`Program::stdlib`].

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use jaic::diagnostics::{Code, Diagnostic};
use jaic::interp::{SandboxHost, SharedHost};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource, VirtualFs};
use jaic::shared::Shared;
use jaic::source::Span;
use jaic::target::{TargetCpu, TargetOs};

use crate::compiler::slash_paths;

type Tweak<'a, T> = Box<dyn FnOnce(&mut T) + 'a>;

/// A program and how to compile it. Nothing is compiled until an expectation is stated.
#[must_use = "state an expectation: `compiles`, `rejected` or `runs`"]
pub struct Program<'a> {
    /// The main file's path, or `None` for a program given as a string.
    main_path: Option<String>,
    main: String,
    files: Vec<(String, String)>,
    stdlib: bool,
    sandbox: bool,
    options: Vec<Tweak<'a, Options>>,
    setup: Vec<Tweak<'a, Compiler>>,
}

impl<'a> Program<'a> {
    /// The program `source`, given to the compiler as a string.
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            main_path: None,
            main: source.into(),
            files: Vec::new(),
            stdlib: false,
            sandbox: false,
            options: Vec::new(),
            setup: Vec::new(),
        }
    }

    /// The program whose main file is `path` and holds `source`.
    pub fn at(path: impl Into<String>, source: impl Into<String>) -> Self {
        let mut program = Self::new(source);

        program.main_path = Some(path.into());
        program
    }

    /// Adds a file to the in-memory file system.
    pub fn file(mut self, path: impl Into<String>, text: impl Into<String>) -> Self {
        self.files.push((path.into(), text.into()));
        self
    }

    /// Adds the module `name` as `/modules/<name>/module.jai`, and makes `/modules` the import
    /// folder and the standard library folder.
    pub fn module(self, name: &str, source: impl Into<String>) -> Self {
        self.file(format!("/modules/{name}/module.jai"), source)
            .options(|options| {
                options.import_paths = vec!["/modules".into()];
                options.preload_stdlib = Some("/modules".into());
            })
    }

    /// Preloads `source`, as `/prelude.jai`.
    pub fn prelude(self, source: impl Into<String>) -> Self {
        self.file("/prelude.jai", source)
            .options(|options| options.preload = Some("/prelude.jai".into()))
    }

    /// Compiles against the repository's standard library, on the real file system.
    pub fn stdlib(mut self) -> Self {
        self.stdlib = true;
        self
    }

    /// Compiles for `os` on `cpu` instead of the host.
    pub fn target(self, os: TargetOs, cpu: TargetCpu) -> Self {
        self.options(move |options| {
            jaic::target::select_os_cpu(options, Some(os), Some(cpu));
        })
    }

    /// Changes any other option.
    pub fn options(mut self, tweak: impl FnOnce(&mut Options) + 'a) -> Self {
        self.options.push(Box::new(tweak));
        self
    }

    /// Changes the compiler before it compiles: a host of the test's own, a step budget.
    pub fn setup(mut self, tweak: impl FnOnce(&mut Compiler) + 'a) -> Self {
        self.setup.push(Box::new(tweak));
        self
    }

    /// Runs compile-time code on a [`SandboxHost`], which keeps what the program writes.
    pub fn sandbox(mut self) -> Self {
        self.sandbox = true;
        self
    }

    /// The program compiles. Warnings are allowed; see [`Compiled::warnings`].
    ///
    /// # Panics
    /// When the program is rejected.
    #[track_caller]
    pub fn compiles(self) -> Compiled {
        let (case, result) = self.compile();

        match result {
            Ok(()) => Compiled {
                case,
            },
            Err(error) => {
                let actual = format!("rejected:\n{}", case.render(&error));

                case.fail("the program compiles", &actual)
            }
        }
    }

    /// The program is rejected. State why on the returned [`Rejected`].
    ///
    /// # Panics
    /// When the program compiles.
    #[track_caller]
    pub fn rejected(self) -> Rejected {
        let (case, result) = self.compile();

        match result {
            Err(error) => Rejected {
                case,
                error,
            },
            Ok(()) => case.fail("the program is rejected", "it compiles"),
        }
    }

    /// The program compiles against the standard library and `main` runs in the sandbox to an
    /// end, by returning or by `exit`.
    ///
    /// # Panics
    /// When the program is rejected or stops with a runtime error.
    #[track_caller]
    pub fn runs(mut self) -> Ran {
        self.stdlib = true;
        self.sandbox = true;

        let mut compiled = self.compiles();

        match compiled.case.compiler.run_program() {
            Ok(exit) => Ran {
                case: compiled.case,
                exit,
            },
            Err(error) => {
                let actual = format!("it stopped:\n{}", compiled.case.render(&error));

                compiled.case.fail("the program runs to its end", &actual)
            }
        }
    }

    fn compile(self) -> (Case, Result<(), Box<Diagnostic>>) {
        let mut options = Options::host();

        options.runtime_support = self.stdlib;

        if self.stdlib {
            assert!(
                self.files.is_empty() && self.main_path.is_none(),
                "the standard library is on the real file system, which holds no virtual files"
            );

            let stdlib = crate::repo::stdlib();

            options.import_paths = vec![stdlib.clone()];
            options.set_stdlib(&NativeFs, &stdlib);
        }

        for tweak in self.options {
            tweak(&mut options);
        }

        let mut compiler = if self.stdlib {
            Compiler::new(options, Arc::new(NativeFs))
        } else {
            let mut fs = VirtualFs::default();

            for (path, text) in &self.files {
                fs.insert(path.as_str(), text.as_bytes());
            }

            if let Some(path) = &self.main_path {
                fs.insert(path.as_str(), self.main.as_bytes());
            }

            Compiler::new(options, Arc::new(fs))
        };
        let host = self.sandbox.then(|| {
            let host = Shared::new(SandboxHost::default());

            compiler
                .ct
                .interp
                .set_host(Box::new(SharedHost(host.clone())));
            host
        });

        for tweak in self.setup {
            tweak(&mut compiler);
        }

        let result = match &self.main_path {
            Some(path) => compiler.compile_program(Path::new(path)),
            None => compiler.compile_sources(&[ProgramSource::String(self.main.clone())]),
        };
        let case = Case {
            compiler,
            host,
            main_path: self.main_path.unwrap_or_else(|| "the program".into()),
            main: self.main,
            files: self.files,
        };

        (case, result)
    }
}

/// A compiled or rejected program, with what is needed to show it.
struct Case {
    compiler: Compiler,
    host: Option<Shared<SandboxHost>>,
    main_path: String,
    main: String,
    files: Vec<(String, String)>,
}

impl Case {
    fn render(&self, diagnostic: &Diagnostic) -> String {
        slash_paths(&self.compiler.render(diagnostic))
    }

    #[track_caller]
    fn fail(&self, expected: &str, actual: &str) -> ! {
        let mut text = format!("expected: {expected}\nactual: {actual}\n");

        for (path, source) in std::iter::once((&self.main_path, &self.main))
            .chain(self.files.iter().map(|(path, source)| (path, source)))
        {
            let _ = writeln!(text, "--- {path}");

            for (number, line) in source.lines().enumerate() {
                let _ = writeln!(text, "{:>4} | {line}", number + 1);
            }
        }

        panic!("{text}");
    }

    fn warnings(&self, code: Code) -> Vec<&Diagnostic> {
        self.compiler
            .diag
            .warnings
            .iter()
            .filter(|warning| warning.code == code)
            .collect()
    }

    #[track_caller]
    fn without(&self, code: Code) {
        let found = self.warnings(code);

        if !found.is_empty() {
            let shown: String = found.iter().map(|w| self.render(w)).collect();

            self.fail(&format!("no `{code:?}` warning"), &shown);
        }
    }

    #[track_caller]
    fn printed(&self, text: &str) {
        let Some(host) = &self.host else {
            panic!("`printed` needs `Program::sandbox`");
        };
        let stdout = String::from_utf8_lossy(&host.borrow().stdout).into_owned();

        if stdout != text {
            self.fail(&format!("output {text:?}"), &format!("output {stdout:?}"));
        }
    }
}

/// A program that compiled.
pub struct Compiled {
    case: Case,
}

impl Compiled {
    /// The warnings with `code`.
    #[must_use]
    pub fn warnings(&self, code: Code) -> Vec<&Diagnostic> {
        self.case.warnings(code)
    }

    /// No warning has `code`.
    #[track_caller]
    pub fn without(&self, code: Code) -> &Self {
        self.case.without(code);
        self
    }

    /// Compile-time code wrote exactly `text` to standard output ([`Program::sandbox`]).
    #[track_caller]
    pub fn printed(&self, text: &str) -> &Self {
        self.case.printed(text);
        self
    }

    /// The compiler, to inspect what it decided.
    #[must_use]
    pub fn compiler(&self) -> &Compiler {
        &self.case.compiler
    }
}

/// A program that was rejected, and the error that stopped it.
pub struct Rejected {
    case: Case,
    error: Box<Diagnostic>,
}

impl Rejected {
    /// The error has `code`.
    #[track_caller]
    pub fn code(&self, code: Code) -> &Self {
        if self.error.code != code {
            self.wrong(&format!("the error `{code:?}`"));
        }

        self
    }

    /// The error's message is exactly `message`.
    #[track_caller]
    pub fn message(&self, message: &str) -> &Self {
        if self.error.message != message {
            self.wrong(&format!("the message {message:?}"));
        }

        self
    }

    /// The error's message, label, notes or help contain `text`. The quoted source does not
    /// count, so a word of the program proves nothing.
    #[track_caller]
    pub fn says(&self, text: &str) -> &Self {
        if !self.said().contains(text) {
            self.wrong(&format!("an error that says {text:?}"));
        }

        self
    }

    /// The error as the user reads it does not contain `text`.
    #[track_caller]
    pub fn never_says(&self, text: &str) -> &Self {
        if self.text().contains(text) {
            self.wrong(&format!("an error that does not say {text:?}"));
        }

        self
    }

    /// What the error itself says, without the source it quotes.
    fn said(&self) -> String {
        let error = &*self.error;
        let label = error.label.iter().map(|label| &**label);
        let notes = error.notes.iter().map(|(_, note)| note.as_str());
        let help = error.help.iter().map(String::as_str);
        let parts = std::iter::once(error.message.as_str())
            .chain(label)
            .chain(notes)
            .chain(help);

        crate::compiler::slash_paths(&parts.collect::<Vec<_>>().join("\n"))
    }

    /// The error points at the place where `needle` starts in the main source, where it occurs
    /// once.
    #[track_caller]
    pub fn at(&self, needle: &str) -> &Self {
        if !self.starts_at(self.error.span, needle) {
            self.wrong(&format!("an error at {needle:?}"));
        }

        self
    }

    /// The notes worded `note` that have a place point, in order, where each of `needles` starts.
    #[track_caller]
    pub fn notes_at(&self, note: &str, needles: &[&str]) -> &Self {
        let spans: Vec<Span> = self
            .error
            .notes
            .iter()
            .filter(|(span, text)| *span != Span::NONE && text == note)
            .map(|(span, _)| *span)
            .collect();
        let all = spans.len() == needles.len()
            && spans
                .iter()
                .zip(needles)
                .all(|(span, needle)| self.starts_at(*span, needle));

        if !all {
            self.wrong(&format!("notes {note:?} at {needles:?}"));
        }

        self
    }

    /// The error as the user reads it.
    #[must_use]
    pub fn text(&self) -> String {
        self.case.render(&self.error)
    }

    /// The compiler, to inspect what it did before it stopped.
    #[must_use]
    pub fn compiler(&self) -> &Compiler {
        &self.case.compiler
    }

    /// The compiler, to ask it for more.
    #[must_use]
    pub fn into_compiler(self) -> Compiler {
        self.case.compiler
    }

    #[track_caller]
    fn starts_at(&self, span: Span, needle: &str) -> bool {
        let mut found = self.case.main.match_indices(needle);
        let (Some((offset, _)), None) = (found.next(), found.next()) else {
            self.case
                .fail(&format!("{needle:?} once in the source"), "it is not");
        };

        self.case
            .compiler
            .src
            .sources
            .try_get(span.file)
            .is_some_and(|file| *file.text == *self.case.main && span.start as usize == offset)
    }

    #[track_caller]
    fn wrong(&self, expected: &str) -> ! {
        let actual = format!("`{:?}`:\n{}", self.error.code, self.text());

        self.case.fail(expected, &actual)
    }
}

/// A program that ran to its end.
pub struct Ran {
    case: Case,
    exit: i32,
}

impl Ran {
    /// Standard output, compile-time code's first, was exactly `text`.
    #[track_caller]
    pub fn prints(&self, text: &str) -> &Self {
        self.case.printed(text);
        self
    }

    /// The program ended with the status `code`.
    #[track_caller]
    pub fn exits(&self, code: i32) -> &Self {
        if self.exit != code {
            self.case.fail(
                &format!("exit status {code}"),
                &format!("exit status {}", self.exit),
            );
        }

        self
    }
}
