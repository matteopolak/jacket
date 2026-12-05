//! The offline git hosts behind a `console` block's `world=` setting.
//!
//! A world is a folder of repositories as they would be on a forge:
//!
//! ```text
//! <world>/github.com/someone/library/
//!     releases        one line per release, oldest first: `v1.2.0 60d` (tag, then its age)
//!     v1.2.0/...      the repository's files at that release
//!     v1.3.0/...
//! ```
//!
//! [`World::open`] turns it into real git repositories (one commit and tag per release, with
//! fixed names and dates, so the commit ids never change), starts a release list on localhost
//! that gives each release the published time of "now minus its age", and copies the project the
//! block runs in into a new git repository. [`World::env`] points git and `jacket dep` at them,
//! so `jacket dep add someone/library` runs for real without the network, and a release that is
//! "20 hours old" is that old on any day.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::dep::types::Age;

/// A world, ready for the commands of one block. Dropping it stops the server and removes its
/// folder.
pub(super) struct World {
    root: PathBuf,
    project: PathBuf,
    base: String,
    /// `https://host/owner/name`, and the bare repository git fetches it from.
    rewrites: Vec<(String, PathBuf)>,
    stop: Arc<AtomicBool>,
}

/// `owner/name` to its releases: the tag and its age in seconds.
type Releases = BTreeMap<String, Vec<(String, i64)>>;

impl World {
    /// Builds the world in `world`, and a git repository holding a copy of `project`.
    pub(super) fn open(world: &Path, project: &Path) -> Result<Self, String> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "jacket-doc-world-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mut this = Self {
            project: root.join("project"),
            root,
            base: String::new(),
            rewrites: Vec::new(),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let releases = this.build(world, project)?;

        this.serve(releases)?;
        Ok(this)
    }

    /// The copy of the project the commands run in.
    pub(super) fn project(&self) -> &Path {
        &self.project
    }

    /// The environment that makes git and `jacket dep` use this world.
    pub(super) fn env(&self) -> Vec<(String, String)> {
        let mut env = vec![
            ("JACKET_FORGE_API".to_owned(), self.base.clone()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
            (
                "GIT_CONFIG_GLOBAL".into(),
                self.root.join("gitconfig").display().to_string(),
            ),
            // The release times cached by an earlier run belong to another world.
            (
                "XDG_CACHE_HOME".into(),
                self.root.join("cache").display().to_string(),
            ),
            (
                "LOCALAPPDATA".into(),
                self.root.join("cache").display().to_string(),
            ),
            (
                "GIT_CONFIG_COUNT".into(),
                (1 + self.rewrites.len()).to_string(),
            ),
            ("GIT_CONFIG_KEY_0".into(), "protocol.file.allow".into()),
            ("GIT_CONFIG_VALUE_0".into(), "always".into()),
        ];

        for (i, (url, bare)) in self.rewrites.iter().enumerate() {
            env.push((
                format!("GIT_CONFIG_KEY_{}", i + 1),
                format!("url.{}.insteadOf", bare.display()),
            ));
            env.push((format!("GIT_CONFIG_VALUE_{}", i + 1), url.clone()));
        }

        env
    }

    fn build(&mut self, world: &Path, project: &Path) -> Result<Releases, String> {
        let mut releases = Releases::new();

        std::fs::create_dir_all(&self.root).map_err(|e| format!("cannot make a folder: {e}"))?;
        std::fs::write(self.root.join("gitconfig"), "")
            .map_err(|e| format!("cannot write a git config: {e}"))?;

        for host in folders(world)? {
            for owner in folders(&host)? {
                for repo in folders(&owner)? {
                    let host_name = file_name(&host);
                    let path = format!("{}/{}", file_name(&owner), file_name(&repo));
                    let (bare, list) = self.repository(&repo, &host_name, &path)?;

                    self.rewrites
                        .push((format!("https://{host_name}/{path}"), bare));
                    releases.insert(path, list);
                }
            }
        }

        copy(project, &self.project)?;
        git(&self.project, &["init", "-q", "-b", "main"])?;
        git(&self.project, &["add", "-A"])?;
        git(&self.project, &["commit", "-q", "-m", "init"])?;
        Ok(releases)
    }

    /// A bare repository with a commit and a tag per line of `repo/releases`, and those lines.
    fn repository(
        &self,
        repo: &Path,
        host: &str,
        path: &str,
    ) -> Result<(PathBuf, Vec<(String, i64)>), String> {
        let text = std::fs::read_to_string(repo.join("releases"))
            .map_err(|e| format!("{}: cannot read releases: {e}", repo.display()))?;
        let work = self.root.join("work").join(host).join(path);
        let bare = self
            .root
            .join("origins")
            .join(host)
            .join(format!("{path}.git"));
        let mut list = Vec::new();

        std::fs::create_dir_all(&work).map_err(|e| format!("cannot make a folder: {e}"))?;
        git(&work, &["init", "-q", "-b", "main"])?;

        for (day, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
            let (tag, age) = line.split_once(' ').ok_or_else(|| {
                format!(
                    "{}: `{line}` is not a tag and an age (`v1.2.0 60d`)",
                    repo.join("releases").display()
                )
            })?;
            let age = Age::parse(age).map_err(|e| format!("{}: {e}", repo.display()))?;

            for entry in std::fs::read_dir(&work).into_iter().flatten().flatten() {
                if entry.file_name() != ".git" {
                    let p = entry.path();
                    let _ = if p.is_dir() {
                        std::fs::remove_dir_all(&p)
                    } else {
                        std::fs::remove_file(&p)
                    };
                }
            }

            copy(&repo.join(tag), &work)?;
            git(&work, &["add", "-A"])?;
            // One day apart, from a fixed start: the ids are the same on every machine.
            let date = format!("2024-01-{:02}T12:00:00Z", day + 1);

            git_at(&work, &["commit", "-q", "-m", tag], &date)?;
            git(&work, &["tag", tag])?;
            list.push((tag.to_owned(), age.seconds()));
        }

        std::fs::create_dir_all(bare.parent().unwrap())
            .map_err(|e| format!("cannot make a folder: {e}"))?;
        git(
            &work,
            &["clone", "-q", "--bare", ".", &bare.display().to_string()],
        )?;
        Ok((bare, list))
    }

    /// Answers `GET /repos/<owner>/<name>/releases` with the list in GitHub's shape, each release
    /// published its age before the request.
    fn serve(&mut self, releases: Releases) -> Result<(), String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("cannot start the release list: {e}"))?;

        self.base = format!(
            "http://{}",
            listener
                .local_addr()
                .map_err(|e| format!("cannot start the release list: {e}"))?
        );
        let releases = Arc::new(Mutex::new(releases));
        let stop = self.stop.clone();

        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }

                let releases = releases.clone();

                std::thread::spawn(move || answer(stream, &releases));
            }
        });
        Ok(())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);

        // Wakes the server so it sees the flag and ends.
        if let Some(addr) = self.base.strip_prefix("http://") {
            let _ = TcpStream::connect(addr);
        }

        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn answer(mut stream: TcpStream, releases: &Mutex<Releases>) {
    // Read the whole head: a request can arrive in several writes, and closing with bytes unread
    // resets the connection before the client reads the answer.
    let mut request = Vec::new();
    let mut chunk = [0u8; 4096];

    while !request.windows(4).any(|w| w == b"\r\n\r\n") && request.len() < 64 * 1024 {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => request.extend_from_slice(&chunk[..n]),
        }
    }

    let request = String::from_utf8_lossy(&request);
    let target = request.split_whitespace().nth(1).unwrap_or("");
    let path = target.split('?').next().unwrap_or("");
    let repo = path
        .split_once("/repos/")
        .and_then(|(_, rest)| rest.strip_suffix("/releases"));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let list = repo.and_then(|r| releases.lock().ok()?.get(r).cloned());
    let (status, body) = match list {
        Some(list) => {
            let items: Vec<String> = list
                .iter()
                .rev()
                .map(|(tag, age)| {
                    format!(
                        r#"{{"tag_name":"{tag}","published_at":"{}","draft":false}}"#,
                        rfc3339(now - age)
                    )
                })
                .collect();

            ("200 OK", format!("[{}]", items.join(",")))
        }
        None => ("404 Not Found", r#"{"message":"Not Found"}"#.to_owned()),
    };

    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// `2024-05-01T12:00:00Z` for Unix seconds.
fn rfc3339(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 {
        mp + 3
    } else {
        mp - 9
    };
    let y = yoe + era * 400 + i64::from(m <= 2);

    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn identity(date: &str) -> Vec<(&'static str, String)> {
    vec![
        ("GIT_AUTHOR_NAME", "docs".into()),
        ("GIT_AUTHOR_EMAIL", "docs@example.com".into()),
        ("GIT_AUTHOR_DATE", date.into()),
        ("GIT_COMMITTER_NAME", "docs".into()),
        ("GIT_COMMITTER_EMAIL", "docs@example.com".into()),
        ("GIT_COMMITTER_DATE", date.into()),
    ]
}

fn check(output: &std::process::Output, dir: &Path, what: &str) -> Result<(), String> {
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {what} in {}: {}",
            dir.display(),
            // `git commit` says "nothing to commit" on stdout.
            [&output.stderr, &output.stdout]
                .map(|text| String::from_utf8_lossy(text).trim().to_owned())
                .join(" ")
                .trim()
        ))
    }
}

/// Runs `git args` in `dir` with the documentation's author, and no user configuration.
fn git(dir: &Path, args: &[&str]) -> Result<(), String> {
    git_at(dir, args, "2024-01-01T00:00:00Z")
}

/// As [`git`], with commits made at `date`.
fn git_at(dir: &Path, args: &[&str], date: &str) -> Result<(), String> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
        .args(args)
        .envs(identity(date))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) {
                "NUL"
            } else {
                "/dev/null"
            },
        )
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;

    check(&output, dir, &args.join(" "))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The folders directly below `dir`, in name order.
fn folders(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();

    out.sort();
    Ok(out)
}

/// Copies the files below `from` into `to`.
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("cannot make {}: {e}", to.display()))?;

    for entry in std::fs::read_dir(from)
        .map_err(|e| format!("cannot read {}: {e}", from.display()))?
        .flatten()
    {
        let target = to.join(entry.file_name());

        if entry.path().is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            // Not `fs::copy`: on Windows it keeps the source's modification time, and git then takes
            // a file of the same size as unchanged when a later release replaces its content.
            let bytes = std::fs::read(entry.path())
                .map_err(|e| format!("cannot read {}: {e}", entry.path().display()))?;

            std::fs::write(&target, bytes)
                .map_err(|e| format!("cannot write {}: {e}", target.display()))?;
        }
    }

    Ok(())
}

#[cfg(test)]
#[path = "world_tests.rs"]
mod tests;
