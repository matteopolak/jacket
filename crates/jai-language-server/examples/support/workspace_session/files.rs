//! Workspace files for the work checker: where its choices come from, copies of the folders it
//! edits, and generated workspaces.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Where a session's decisions come from (the same shape as the typing checker's).
pub(crate) trait Choices {
    /// A number below `n` (`n` is at least 1).
    fn below(&mut self, n: usize) -> usize;

    fn chance(&mut self, numerator: usize, denominator: usize) -> bool {
        self.below(denominator) < numerator
    }
}

/// splitmix64, so a seed reproduces a session on every platform.
pub(crate) struct Seeded(pub u64);

impl Choices for Seeded {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;

        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}


/// What a workspace is made of.
pub(crate) struct Source {
    /// The workspace folder, copied for the session so the server's writes stay out of the source.
    pub copy_of: PathBuf,
    /// The stdlib the server reads (a copy: stdlib saves are made in it).
    pub stdlib: PathBuf,
}

/// A copy of `from` under `to` with the files a check can need (no build output, no VCS state,
/// nothing over a megabyte).
pub(crate) fn copy_tree(from: &Path, to: &Path, only: Option<&BTreeSet<String>>) {
    let _ = std::fs::create_dir_all(to);

    for entry in std::fs::read_dir(from).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();

        if matches!(
            name.as_str(),
            ".git" | "target" | "node_modules" | ".jacket"
        ) {
            continue;
        }

        let path = entry.path();

        if path.is_dir() {
            if only.is_none_or(|o| o.contains(&name)) {
                copy_tree(&path, &to.join(&name), None);
            }
        } else if entry.metadata().is_ok_and(|m| m.len() < 1 << 20) {
            let _ = std::fs::copy(&path, to.join(&name));
        }
    }
}

/// A copy of `stdlib` that stays for the process, made with the file system's cheap copy where it
/// has one, so stdlib saves can be made in it.
pub(crate) fn stdlib_copy(stdlib: &Path) -> PathBuf {
    static COPY: OnceLock<PathBuf> = OnceLock::new();

    COPY.get_or_init(|| {
        let base = std::env::temp_dir().join(format!("jaic-wsfuzz-stdlib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);

        std::fs::create_dir_all(&base).expect("temp dir");
        let flag = if cfg!(target_os = "macos") {
            "-c"
        } else {
            "--reflink=auto"
        };
        let status = std::process::Command::new("cp")
            .args(["-R", flag])
            .arg(stdlib)
            .arg(base.join("stdlib"))
            .status();

        if !status.is_ok_and(|s| s.success()) {
            copy_tree(stdlib, &base.join("stdlib"), None);
        }

        jaic::paths::canonicalize_or_absolute(base.join("stdlib")).expect("stdlib copy")
    })
    .clone()
}


/// A small multi-program workspace: `programs` programs that `#load` some of the shared files and
/// `#import` some of the modules next to them.
pub(crate) fn generate(
    dir: &Path,
    programs: usize,
    shared: usize,
    modules: usize,
    choices: &mut impl Choices,
) {
    let _ = std::fs::create_dir_all(dir);
    let mut entries = Vec::new();

    for s in 0..shared {
        let uses = if s > 0 && choices.chance(1, 2) {
            format!("#load \"shared{}.jai\";\n", s - 1)
        } else {
            String::new()
        };
        let body = if s > 0 && !uses.is_empty() {
            format!(
                "shared{s} :: (x: int) -> int {{\n    y := shared{}(x);\n    return y + {s};\n}}\n",
                s - 1
            )
        } else {
            format!("shared{s} :: (x: int) -> int {{\n    return x + {s};\n}}\n")
        };

        write(dir, &format!("shared{s}.jai"), &format!("{uses}{body}"));
    }

    for m in 0..modules {
        let folder = dir.join("modules").join(format!("Mod{m}"));

        let _ = std::fs::create_dir_all(&folder);

        write(
            &folder,
            "module.jai",
            &format!(
                "mod{m} :: (a: int) -> int {{\n    return a * {};\n}}\n",
                m + 2
            ),
        );
    }

    for p in 0..programs {
        let mut text = String::from("#import \"Basic\";\n");
        let mut calls = String::new();

        for s in 0..shared {
            if choices.chance(1, 2) {
                text.push_str(&format!("#load \"shared{s}.jai\";\n"));
                calls.push_str(&format!("    total += shared{s}({p});\n"));
            }
        }

        for m in 0..modules {
            if choices.chance(1, 2) {
                text.push_str(&format!("#import \"Mod{m}\";\n"));
                calls.push_str(&format!("    total += mod{m}({p});\n"));
            }
        }

        text.push_str(&format!(
            "\nmain :: () {{\n    total := 0;\n{calls}    print(\"%\\n\", total);\n}}\n"
        ));
        write(dir, &format!("prog{p}.jai"), &text);
        entries.push(format!("\"prog{p}.jai\""));
    }

    write(
        dir,
        "jacket.toml",
        &format!("[project]\nentry = [{}]\n", entries.join(", ")),
    );
}

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).expect("write workspace file");
}
