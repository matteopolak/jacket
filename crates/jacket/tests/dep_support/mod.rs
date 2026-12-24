//! Local bare git repositories and a project to add them to, so `jacket dep` runs against real
//! git without touching the network.
#![allow(dead_code)]
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::TempDir;

pub(crate) mod forge;

/// Whether the tests run as root, for which a read-only file is still writable, so a test that
/// needs a permission failure cannot make one. Prints why the test is skipped when it is.
///
/// ```ignore
/// if dep_support::cannot_deny_writes() {
///     return;
/// }
/// ```
#[cfg(unix)]
pub(crate) fn cannot_deny_writes() -> bool {
    let id = Command::new("id").arg("-u").output().expect("id runs");
    let root = String::from_utf8_lossy(&id.stdout).trim() == "0";

    if root {
        eprintln!("skipped: running as root, where a read-only file can still be written");
    }

    root
}

/// Windows refuses to write a read-only file, whoever asks.
#[cfg(windows)]
pub(crate) fn cannot_deny_writes() -> bool {
    false
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .expect("git runs");

    assert!(
        output.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A repository with a bare copy to depend on. Commits go to the working copy and are pushed.
pub(crate) struct Origin {
    pub bare: PathBuf,
    pub work: PathBuf,
}

impl Origin {
    pub(crate) fn new(root: &Path, name: &str, files: &[(&str, &str)]) -> Self {
        let work = root.join("work").join(name);
        let bare = root.join("origins").join(format!("{name}.git"));

        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(bare.parent().unwrap()).unwrap();
        git(&work, &["init", "-q", "-b", "main"]);
        let origin = Self {
            bare,
            work,
        };

        origin.write(files);
        origin.commit("first");
        git(
            &origin.work,
            &["clone", "-q", "--bare", ".", origin.bare.to_str().unwrap()],
        );
        git(
            &origin.work,
            &["remote", "add", "origin", origin.bare.to_str().unwrap()],
        );
        git(&origin.work, &["fetch", "-q", "origin"]);
        git(&origin.work, &["branch", "-q", "-u", "origin/main"]);
        origin
    }

    pub(crate) fn write(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            let full = self.work.join(path);

            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        }
    }

    /// Commits everything and pushes; returns the commit.
    pub(crate) fn commit(&self, message: &str) -> String {
        git(&self.work, &["add", "-A"]);
        git(
            &self.work,
            &["commit", "-q", "--allow-empty", "-m", message],
        );

        if git(&self.work, &["remote"]).contains("origin") {
            git(&self.work, &["push", "-q", "origin", "HEAD:main"]);
        }

        git(&self.work, &["rev-parse", "HEAD"])
    }

    /// Adds `files`, commits, and tags the commit.
    pub(crate) fn release(&self, tag: &str, files: &[(&str, &str)]) -> String {
        self.write(files);
        let commit = self.commit(tag);

        self.tag(tag);
        commit
    }

    pub(crate) fn tag(&self, tag: &str) {
        git(&self.work, &["tag", "-f", tag]);
        git(
            &self.work,
            &["push", "-q", "-f", "origin", &format!("refs/tags/{tag}")],
        );
    }

    /// Where the repository is cloned from, spelled with `/` so a manifest can hold it in a TOML
    /// string on every host.
    pub(crate) fn url(&self) -> String {
        self.bare.to_string_lossy().replace('\\', "/")
    }

    /// Makes `inner` a submodule of this repository at `modules/<name>`, checked out at `at`
    /// (a tag or commit of `inner`). Commit afterwards.
    pub(crate) fn nest(&self, inner: &Origin, name: &str, at: &str) {
        let path = format!("modules/{name}");

        if !self.work.join(&path).join(".git").exists() {
            git(
                &self.work,
                &[
                    "-c",
                    "protocol.file.allow=always",
                    "submodule",
                    "add",
                    "-q",
                    "--force",
                    &inner.url(),
                    &path,
                ],
            );
        }

        let sub = self.work.join(&path);

        git(&sub, &["fetch", "-q", "--tags", "origin"]);
        git(&sub, &["checkout", "-q", at]);
    }
}

/// A git repository with a `jacket.toml`, to run `jacket dep` in.
pub(crate) struct Project {
    pub root: TempDir,
    pub dir: PathBuf,
    /// `(url, local path)`: git is told to fetch `url` from the path.
    rewrites: RefCell<Vec<(String, String)>>,
}

pub(crate) struct Run {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Project {
    /// A project whose `[resolver]` waives the release-age policy (`min-release-age = "0"`), for
    /// tests of everything but the policy: their origins are local repositories with no
    /// release times.
    pub(crate) fn waived(toml: &str) -> Self {
        let waiver = "min-release-age = \"0\"\n";
        let toml = match toml.split_once("[resolver]\n") {
            Some((before, after)) => format!("{before}[resolver]\n{waiver}{after}"),
            None => format!("{toml}\n[resolver]\n{waiver}"),
        };

        Self::new(&toml)
    }

    pub(crate) fn new(toml: &str) -> Self {
        let root = TempDir::new("dep");
        let dir = root.join("project");

        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("jacket.toml"), toml).unwrap();
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "init"]);
        Self {
            root,
            dir,
            rewrites: RefCell::default(),
        }
    }

    pub(crate) fn jacket(&self, args: &[&str]) -> Run {
        self.jacket_env(args, &[])
    }

    /// Makes git fetch `url` (as `https://github.com/someone/lib`) from a local repository.
    pub(crate) fn rewrite(&self, url: &str, local: &str) {
        self.rewrites.borrow_mut().push((url.into(), local.into()));
    }

    pub(crate) fn jacket_env(&self, args: &[&str], env: &[(&str, &str)]) -> Run {
        self.program_env(Path::new(env!("CARGO_BIN_EXE_jacket")), args, env)
    }

    /// `jacket_env` with the jacket at `program`.
    pub(crate) fn program_env(&self, program: &Path, args: &[&str], env: &[(&str, &str)]) -> Run {
        let rewrites = self.rewrites.borrow();
        let mut all: Vec<(String, String)> =
            vec![("GIT_CONFIG_COUNT".into(), (1 + rewrites.len()).to_string())];

        for (i, (url, local)) in rewrites.iter().enumerate() {
            all.push((
                format!("GIT_CONFIG_KEY_{}", i + 1),
                format!("url.{local}.insteadOf"),
            ));
            all.push((format!("GIT_CONFIG_VALUE_{}", i + 1), url.clone()));
        }

        let mut pairs: Vec<(&str, &str)> =
            all.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();

        pairs.extend_from_slice(env);
        run_program(program, &self.dir, &self.root, args, &pairs)
    }

    pub(crate) fn toml(&self) -> String {
        std::fs::read_to_string(self.dir.join("jacket.toml")).unwrap()
    }

    pub(crate) fn commit_count(&self) -> usize {
        git(&self.dir, &["rev-list", "--count", "HEAD"])
            .parse()
            .unwrap()
    }
}

pub(crate) fn run_in(dir: &Path, root: &Path, args: &[&str], env: &[(&str, &str)]) -> Run {
    let program = Path::new(env!("CARGO_BIN_EXE_jacket"));

    run_program(program, dir, root, args, env)
}

fn run_program(
    program: &Path,
    dir: &Path,
    root: &Path,
    args: &[&str],
    env: &[(&str, &str)],
) -> Run {
    let mut command = Command::new(program);

    command
        .current_dir(dir)
        .args(args)
        .env("HOME", root.join("home"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("LOCALAPPDATA", root.join("cache"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        // A harness that sets these would hide how jacket picks its own ssh options.
        .env_remove("GIT_SSH_COMMAND")
        .env_remove("GIT_SSH")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        // Local bare repositories stand in for remotes, including nested ones.
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "protocol.file.allow")
        .env("GIT_CONFIG_VALUE_0", "always");

    for (k, v) in env {
        command.env(k, v);
    }

    let output = command.output().expect("jacket runs");

    Run {
        code: output.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&output.stdout).into_owned(),
        err: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// A `git` that runs the real one after `before` (shell, with `$REAL` and the arguments), put
/// first on `PATH`; returns that `PATH` for `jacket_env`.
///
/// Unix only, as are the tests that use it: the stand-in is a shell script, and Windows starts
/// only an `.exe` by the name `git`.
#[cfg(unix)]
pub(crate) fn git_shim(root: &Path, before: &str) -> String {
    let real = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .expect("sh runs");
    let real = String::from_utf8_lossy(&real.stdout).trim().to_string();
    let bin = root.join("shim-bin");

    std::fs::create_dir_all(&bin).unwrap();
    let script = bin.join("git");

    test_support::program::write(
        &script,
        format!(
            "#!/bin/sh\nREAL={real}\nSHIM_DIR={}\n{before}\nexec \"$REAL\" \"$@\"\n",
            bin.display()
        ),
    );
    let real_dir = Path::new(&real)
        .parent()
        .map_or(String::new(), |p| p.display().to_string());
    format!("{}:{real_dir}:/usr/bin:/bin", bin.display())
}
