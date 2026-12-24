//! Programs that run many cases from one compile: each case's source is a module of a generated
//! program that runs the case whose number it is given. A root's doc examples and its golden
//! programs are built this way, one process per case, so every case keeps its own output, exit
//! status and timeout while the front end, code generation and link happen once.
//!
//! The compiler's diagnostics name the files a case came from, so a case it rejects is dropped
//! and the rest built again; the dropped case is built alone by its own check, which reports its
//! own errors. Diagnostics that name no case split the group in halves.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::build::{Toolchain, compile_output, program_and_args};
use super::exec::{Invocation, OutputOneStart};
use super::golden;

/// The environment variable that names the golden case to run.
const CASE_VARIABLE: &str = "JACKET_SHARED_CASE";

/// What the generated program does around the cases.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Flavor {
    /// Doc examples: run through the Testing module, which fails the process on a failed check.
    Doc,
    /// Golden programs: `main` is called as the program's own.
    Golden,
}

/// How a group is compiled.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    /// Built to run.
    Run,
    /// Only type-checked, with the procedures nothing calls too.
    Check,
}

/// One case of a group.
pub(super) struct Unit {
    /// The case's number: its argument to the built program.
    pub index: usize,
    /// The file that becomes the case's module.
    pub import: PathBuf,
    /// Texts a diagnostic in this case's file starts with (`PATH:`).
    pub marks: Vec<String>,
}

/// The cases of a run that were built together.
#[derive(Default)]
pub(crate) struct Shared {
    /// Cases type-checked with the others and found sound.
    checked: BTreeSet<usize>,
    /// The program that runs each built case.
    exes: BTreeMap<usize, PathBuf>,
}

/// The most cases one program holds, so a root with many cases still builds on several cores.
pub(super) const CHUNK: usize = 24;

/// A group of cases to build as one program.
pub(crate) struct Task {
    pub(super) units: Vec<Unit>,
    pub(super) flavor: Flavor,
    pub(super) kind: Group,
    /// Where its programs are written.
    pub(super) dir: PathBuf,
}

impl Task {
    pub(super) fn units(&self) -> &[Unit] {
        &self.units
    }

    /// Builds the group.
    pub(super) fn build(
        &self,
        root_flags: &[String],
        toolchain: &Toolchain,
        cwd: &Path,
    ) -> Vec<Done> {
        build(
            &self.units,
            self.flavor,
            self.kind,
            root_flags,
            toolchain,
            (&self.dir, cwd),
        )
    }
}

/// What building one group gave: the cases that went in, and the program for a `Run` group.
pub(super) struct Done {
    pub sound: BTreeSet<usize>,
    pub exe: Option<PathBuf>,
}

impl Shared {
    /// A group with nothing built.
    pub(super) const EMPTY: Self = Self {
        checked: BTreeSet::new(),
        exes: BTreeMap::new(),
    };

    pub(super) fn add(&mut self, done: Done) {
        match done.exe {
            Some(exe) => self
                .exes
                .extend(done.sound.into_iter().map(|index| (index, exe.clone()))),
            None => self.checked.extend(done.sound),
        }
    }

    /// Whether case `index` was type-checked together with the others and passed.
    pub(crate) fn is_checked(&self, index: usize) -> bool {
        self.checked.contains(&index)
    }

    /// The command that runs case `index` of its built program, if it was built. A golden
    /// program (`name` is the name it runs under) is told its case by the environment, so its
    /// arguments are its own, and runs from a link to the program called `name`.
    pub(crate) fn invocation(
        &self,
        index: usize,
        toolchain: &Toolchain,
        cwd: &Path,
        name: Option<&str>,
    ) -> Option<Invocation> {
        let exe = self.exes.get(&index)?;
        let mut env = toolchain.jaic_env();
        let (program, args) = match name {
            None => program_and_args(exe, &toolchain.runner, &[index.to_string()]),
            Some(name) => {
                env.push((CASE_VARIABLE.into(), index.to_string()));
                let folder = exe.with_extension(format!("case-{index}"));
                let linked = folder.join(name);

                if !linked.is_file() {
                    std::fs::create_dir_all(&folder).ok()?;
                    std::fs::hard_link(exe, &linked)
                        .or_else(|_| std::fs::copy(exe, &linked).map(|_| ()))
                        .ok()?;
                    // Libraries are found beside the program, so the link gets them too: the
                    // ones the linker placed beside the program, and `JACKET_TEST_DLLS`.
                    link_libraries_beside(exe, &folder);
                    super::build::stage_dlls(&linked).ok()?;
                }

                (linked, Vec::new())
            }
        };

        Some(Invocation {
            program,
            args,
            cwd: cwd.to_path_buf(),
            env,
            ..Invocation::default()
        })
    }
}

/// Puts the `.dll` files that sit beside `exe` (the libraries the linker placed for it) into
/// `folder`, hard-linked where the volume allows and copied otherwise, so a program linked into
/// `folder` starts on Windows. A file that is already there stays.
///
/// ```ignore
/// link_libraries_beside(Path::new("batch/golden-batch-1"), Path::new("batch/golden-batch-1.case-0"));
/// ```
fn link_libraries_beside(exe: &Path, folder: &Path) {
    let Some(entries) = exe.parent().and_then(|dir| std::fs::read_dir(dir).ok()) else {
        return;
    };

    for entry in entries.flatten() {
        let from = entry.path();
        let to = folder.join(entry.file_name());
        let is_dll = from
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dll"));

        if is_dll && !to.exists() {
            let _ =
                std::fs::hard_link(&from, &to).or_else(|_| std::fs::copy(&from, &to).map(|_| ()));
        }
    }
}

/// The program that imports the cases `units` as modules and runs the one it is told.
fn source(units: &[&Unit], flavor: Flavor) -> String {
    let mut out = String::from("// Written by `jacket test`: cases of one root built together.\n");

    out.push_str("#import \"Basic\";\n");

    match flavor {
        Flavor::Doc => out.push_str("__jacket_doc_testing :: #import \"Extensions/Testing\";\n"),
        Flavor::Golden => out.push_str("__jacket_env :: #import \"Extensions/System\";\n"),
    }

    for unit in units {
        out.push_str(&format!(
            "ex_{0} :: #import,file \"{1}\";\n",
            unit.index,
            jacket_config::to_slash(&unit.import.to_string_lossy())
        ));
    }

    out.push_str("__jacket_shared_main :: () {\n");
    out.push_str(match flavor {
        Flavor::Doc => {
            "    arguments := get_command_line_arguments();\n    \
             name := ifx arguments.count > 1 then arguments[1] else \"\";\n"
        }
        Flavor::Golden => {
            "    name := __jacket_env.environment_variable(\"JACKET_SHARED_CASE\");\n"
        }
    });

    for unit in units {
        let call = match flavor {
            Flavor::Doc => format!(
                "__jacket_doc_testing.run_example(ex_{}.__jacket_doc_example)",
                unit.index
            ),
            Flavor::Golden => format!("ex_{}.main()", unit.index),
        };

        out.push_str(&format!(
            "    if name == \"{}\" {{ {call}; return; }}\n",
            unit.index
        ));
    }

    out.push_str(
        "    print(\"no case %\\n\", name, to_standard_error = true);\n}\n\
         #run {\n    \
         C :: #import \"Compiler\";\n    \
         B :: #import \"Basic\";\n    \
         options := C.get_build_options();\n    \
         options.entry_point_name = \"__jacket_shared_main\";\n    \
         C.set_build_options(options);\n    B.array_free(options.import_path);\n}\n",
    );
    out
}

/// The cases a compiler's diagnostics point into.
fn failed(diagnostics: &str, units: &[&Unit]) -> BTreeSet<usize> {
    units
        .iter()
        .filter(|unit| unit.marks.iter().any(|mark| diagnostics.contains(mark)))
        .map(|unit| unit.index)
        .collect()
}

/// Compiles `units` as programs of `kind`, in `dir` (`cwd` is where the compiler runs). Cases the
/// compiler rejects are left out; the result is each program that built, with its cases. Fewer
/// than two cases are not worth a program of their own.
pub(super) fn build(
    units: &[Unit],
    flavor: Flavor,
    kind: Group,
    root_flags: &[String],
    toolchain: &Toolchain,
    (dir, cwd): (&Path, &Path),
) -> Vec<Done> {
    let all: Vec<&Unit> = units.iter().collect();
    let mut done = Vec::new();
    let mut attempts = 0;

    settle(
        &all,
        (flavor, kind),
        root_flags,
        toolchain,
        (dir, cwd),
        &mut attempts,
        &mut done,
    );
    done
}

fn settle(
    units: &[&Unit],
    (flavor, kind): (Flavor, Group),
    root_flags: &[String],
    toolchain: &Toolchain,
    (dir, cwd): (&Path, &Path),
    attempts: &mut usize,
    done: &mut Vec<Done>,
) {
    // A bounded number of programs per group, so a hopeless group ends.
    if units.len() < 2 || *attempts >= 12 {
        return;
    }

    *attempts += 1;
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join(format!("batch-{attempts}.jai"));

    if std::fs::write(&path, source(units, flavor)).is_err() {
        return;
    }

    // Each doc example is a module of the batch: have what nothing in it calls checked too, as
    // when it is built alone.
    let mut flags = root_flags.to_vec();

    if matches!(flavor, Flavor::Doc) {
        flags.extend(["-check_unused_in".to_string(), dir.display().to_string()]);
    }

    let result = match kind {
        Group::Run => golden::executable(&path, &flags, toolchain, dir, cwd).map(Some),
        Group::Check => toolchain
            .jaic_command()
            .arg(&path)
            .args(match flavor {
                Flavor::Doc => &["-check", "-quiet"][..],
                Flavor::Golden => &["-check", "-no_dce", "-quiet"],
            })
            .args(&toolchain.flags)
            .args(&flags)
            .current_dir(dir)
            .output_one_start()
            .map_err(|error| error.to_string())
            .and_then(|output| {
                if output.status.success() {
                    Ok(None)
                } else {
                    Err(compile_output(&output))
                }
            }),
    };

    match result {
        Ok(exe) => done.push(Done {
            sound: units.iter().map(|unit| unit.index).collect(),
            exe,
        }),
        Err(diagnostics) => {
            let bad = failed(&diagnostics, units);

            if bad.is_empty() {
                let (first, second) = units.split_at(units.len() / 2);
                let args = (flavor, kind);

                settle(
                    first,
                    args,
                    root_flags,
                    toolchain,
                    (dir, cwd),
                    attempts,
                    done,
                );
                settle(
                    second,
                    args,
                    root_flags,
                    toolchain,
                    (dir, cwd),
                    attempts,
                    done,
                );
            } else {
                let rest: Vec<&Unit> = units
                    .iter()
                    .copied()
                    .filter(|unit| !bad.contains(&unit.index))
                    .collect();

                settle(
                    &rest,
                    (flavor, kind),
                    root_flags,
                    toolchain,
                    (dir, cwd),
                    attempts,
                    done,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(index: usize, mark: &str) -> Unit {
        Unit {
            index,
            import: PathBuf::from(format!("/w/{mark}.jai")),
            marks: vec![format!("{mark}.jai:")],
        }
    }

    #[test]
    fn diagnostics_name_the_cases_they_point_into() {
        let (a, b, c) = (
            unit(3, "/ex-3/doc"),
            unit(12, "/ex-12/doc"),
            unit(5, "/ex-5/doc"),
        );
        let text = "/w/ex-3/doc.jai:4:1: error: x\n/w/ex-12/doc.jai:2: y\n/w/complex-5/doc.jai:1\n";

        assert_eq!(failed(text, &[&a, &b, &c]), BTreeSet::from([3, 12]));
    }

    #[test]
    fn the_program_runs_the_case_it_is_told() {
        let a = unit(1, "a");
        let b = unit(2, "b");
        let text = source(&[&a, &b], Flavor::Golden);

        assert!(text.contains("ex_1 :: #import,file \"/w/a.jai\";"));
        assert!(text.contains("if name == \"2\" { ex_2.main(); return; }"));
        let text = source(&[&a], Flavor::Doc);

        assert!(text.contains("run_example(ex_1.__jacket_doc_example)"));
    }
}
