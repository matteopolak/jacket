//! The `jacket dep` commands. Each reads the project, asks git through [`Git`] and writes
//! `jacket.toml` through [`manifest`].
use std::path::Path;

use jacket_config::Dependency;
use jaic::progress::view::{Glyph, NARROW, count};

use super::adopt::{fresh_seed, init};
use super::bindings;
use super::check;
use super::claim;
use super::dedupe;
use super::forge::{self, Repo};
use super::git::Git;
use super::git::RemoteTag;
use super::inspect::{Wanted, inspect};
use super::package;
use super::policy::{self, Policy};
use super::resolve::{self, Ask, Asked, Reading, Recorded};
use super::snapshot::Snapshot;
use super::spec::{self, At, RepoUrl, Source};
use super::types::{Age, CommitId, SubPath, Target};
use super::version::{Scheme, Tagged};
use super::view::Held;
use super::{Action, Ctx, DepError, Project, Result, manifest};

/// The submodule folder of an entry, relative to the project.
pub(super) fn path_of(name: &str, entry: &Dependency) -> Result<SubPath> {
    let text = entry
        .path
        .clone()
        .unwrap_or_else(|| format!("modules/{name}"));
    SubPath::parse(&text).map_err(|e| DepError::new(format!("{name}: {e}")))
}

/// The repository an entry names. A project's entries are checked when it is read, so this
/// fails only for an entry built since.
pub(super) fn source_of(entry: &Dependency) -> Result<Source> {
    Source::parse(&entry.git).map_err(DepError::new)
}

/// The address git fetches for an entry; a relative local path is read from the project's folder.
pub(super) fn url_of(project: &Project, entry: &Dependency) -> Result<RepoUrl> {
    source_of(entry).map(|s| s.resolved(&project.dir).url())
}

pub(super) fn short<T: AsRef<str> + ?Sized>(commit: &T) -> &str {
    let commit = commit.as_ref();
    &commit[..commit.len().min(7)]
}

/// What an entry asks for, as `jacket dep list` writes it.
pub(super) fn asked(entry: &Dependency) -> String {
    let text = match Asked::of(entry) {
        Ok(Asked::Range(range)) => range.to_string(),
        Ok(Asked::Tag(tag)) => tag.to_string(),
        Ok(Asked::Rev(rev)) => format!("rev {rev}"),
        Ok(Asked::Unpinned) | Err(_) => "-".into(),
    };

    if entry.shared {
        format!("{text} (shared)")
    } else {
        text
    }
}

/// A commit chosen for an entry, and how the entry records it.
pub(super) struct Pin {
    pub commit: Target,
    pub tag: Option<String>,
    pub rev: Option<String>,
    pub version: Option<String>,
}

pub(super) fn dispatch(action: Action, cwd: &Path, ctx: &mut Ctx) -> Result<bool> {
    // The recipes are jacket's own, so no project is needed.
    if let Action::Search {
        text,
    } = &action
    {
        return bindings::search(ctx, text.as_deref()).map(|()| true);
    }

    if let Action::Fill {
        names,
        out,
    } = &action
    {
        return bindings::fill(ctx, names, &cwd.join(out)).map(|()| true);
    }

    // A program of its own needs no project.
    if let Action::Sync {
        file: Some(file),
        targets,
    } = &action
    {
        return super::sync::single(ctx, &cwd.join(file), targets).map(|()| true);
    }

    let mut project = Project::open(cwd)?;

    ctx.git.preflight(&project.dir)?;

    // Held until the command ends. The project is read again under it: the command waited for
    // may have changed it.
    let _lock = match action {
        Action::List {
            ..
        }
        | Action::Check {
            ..
        } => None,
        _ => {
            let lock = claim::lock(ctx, &project.dir)?;

            project = Project::open(cwd)?;
            Some(lock)
        }
    };

    // Not before the wait for the lock, which an interrupt ends at once.
    ctx.finishing = claim::finish_first(&action);

    if asks_forges(&action, &project) {
        ctx.forge.preflight()?;
    }

    match action {
        Action::Add {
            spec,
            name,
            module,
            scheme,
            tag_prefix,
            min_release_age,
        } => {
            let options = AddOptions {
                name,
                module,
                scheme,
                tag_prefix,
                min_release_age,
            };

            match bindings::named(&spec)? {
                Some(library) => bindings::add(ctx, &mut project, &library, spec, options),
                None => add(ctx, &mut project, cwd, spec, options),
            }
            .map(|()| true)
        }
        Action::Remove {
            name,
        } => remove(ctx, &mut project, &name).map(|()| true),
        Action::List {
            all_tags,
            offline,
        } => super::listing::list(ctx, &project, all_tags, offline),
        Action::Update {
            name,
            to,
            min_release_age,
        } => update(ctx, &mut project, name.as_deref(), to, min_release_age).map(|()| true),
        Action::Sync {
            targets, ..
        } => super::sync::sync(ctx, &mut project, &targets, None).map(|()| true),
        Action::Search {
            ..
        }
        | Action::Fill {
            ..
        } => unreachable!("answered before the project is read"),
        Action::Check {
            offline,
        } => check::check(ctx, &project, offline),
        Action::Init {
            reseed,
        } => init(ctx, &mut project, reseed).map(|()| true),
    }
}

/// Whether the command may ask a forge for release times: a release-age policy applies to the
/// project or one of its entries, and the command is not offline.
fn asks_forges(action: &Action, project: &Project) -> bool {
    match action {
        Action::Remove {
            ..
        } => return false,
        // Only a library's entry can need a version chosen.
        Action::Sync {
            ..
        } if !project.config.dependencies.values().any(bindings::is) => return false,
        Action::List {
            offline: true, ..
        }
        | Action::Check {
            offline: true,
        } => return false,
        _ => {}
    }

    let resolver = &project.config.resolver;
    let active = |entry: &Dependency| {
        Policy::from_config(resolver, entry).is_ok_and(|policy| policy.active())
    };

    active(&Dependency::default()) || project.config.dependencies.values().any(active)
}

pub(super) fn say(ctx: &mut Ctx, text: String) {
    let _ = writeln!(ctx.out, "{text}");
}

/// Prints `lines`, one to a line.
pub(super) fn show(ctx: &mut Ctx, lines: &[String]) {
    for line in lines {
        say(ctx, line.clone());
    }
}

/// The rows a shared copy made while the command ran, then the releases held back, for the
/// result that is about to print.
pub(super) fn extras(ctx: &mut Ctx, label_width: usize) -> Vec<String> {
    let view = ctx.view;
    let mut lines = std::mem::take(&mut ctx.rows);

    for held in std::mem::take(&mut ctx.held) {
        lines.extend(held.lines(view, "held back", label_width));
    }

    lines
}

fn newest_list(tags: &[Tagged]) -> String {
    let names: Vec<&str> = tags.iter().take(5).map(|t| t.tag.as_str()).collect();

    if names.is_empty() {
        "it has no tags that read as versions".to_string()
    } else {
        format!("its newest versions are {}", names.join(", "))
    }
}

/// How a version stands against the release-age policy.
pub(super) enum Verdict {
    Allowed,
    TooNew {
        age: i64,
        required: i64,
    },
    Unknown(String),
}

/// The policy as it applies to one dependency.
pub(super) struct Gate {
    pub(super) name: String,
    pub(super) entry: Dependency,
    pub(super) policy: Policy,
    pub(super) repo: Option<Repo>,
    /// Why there is no age to check when `repo` is `None`.
    no_record: String,
    /// The command takes `--min-release-age`, so the override note names it.
    flag: bool,
}

impl Gate {
    pub(super) fn new(
        project: &Project,
        name: &str,
        entry: &Dependency,
        url: &RepoUrl,
    ) -> Result<Self> {
        Self::from_resolver(&project.config.resolver, name, entry, url)
    }

    /// The gate of `entry` under `resolver`'s policy.
    pub(super) fn from_resolver(
        resolver: &jacket_config::Resolver,
        name: &str,
        entry: &Dependency,
        url: &RepoUrl,
    ) -> Result<Self> {
        let policy = Policy::from_config(resolver, entry)
            .map_err(|e| DepError::new(format!("{name}: {e}")))?;

        Ok(Self {
            name: name.to_string(),
            entry: entry.clone(),
            policy,
            repo: url.host_and_repo().map(|(host, path)| Repo {
                host,
                path,
            }),
            no_record: if url.is_local() {
                "a local path keeps no release times".into()
            } else {
                format!("`{}` keeps no release times jacket can read", url.as_str())
            },
            flag: false,
        })
    }

    /// For `add` and `update`, whose `--min-release-age` records the waiver.
    #[must_use]
    pub(super) fn with_flag(mut self) -> Self {
        self.flag = true;
        self
    }

    pub(super) fn active(&self) -> bool {
        self.policy.active()
    }

    pub(super) fn check(&self, ctx: &mut Ctx, tag: &str, commit: &CommitId) -> Verdict {
        if !self.active() {
            return Verdict::Allowed;
        }

        let Some(repo) = &self.repo else {
            return Verdict::Unknown(self.no_record.clone());
        };

        match forge::published(ctx.forge, ctx.cache, repo, tag, commit) {
            Ok(published) => {
                let age = ctx.now - published;
                let required = self.policy.required(&self.name, tag);

                if age >= required {
                    Verdict::Allowed
                } else {
                    Verdict::TooNew {
                        age,
                        required,
                    }
                }
            }
            Err(unknown) => Verdict::Unknown(unknown.to_string()),
        }
    }

    /// Why a version `age` seconds old that must wait `required` is not accepted yet:
    /// `was published 20 hours ago; min-release-age is 3d`, with the jitter when there is one.
    fn too_new(&self, age: i64, required: i64) -> String {
        let mut said = format!(
            "was published {}; min-release-age is {}",
            policy::ago(age),
            self.policy.min_age.unwrap_or(Age::ZERO)
        );

        if let Some(jitter) = self.policy.jitter.filter(|jitter| *jitter > Age::ZERO) {
            said.push_str(&format!(
                ", plus up to {jitter} of jitter (this version waits {})",
                policy::span(required)
            ));
        }

        said
    }

    /// The release `tag`, `age` seconds old, that must be `required` seconds old.
    fn held(&self, tag: &str, age: i64, required: i64) -> Held {
        Held {
            name: self.name.clone(),
            tag: tag.to_string(),
            age,
            required,
            min_age: self.policy.min_age.unwrap_or(Age::ZERO).to_string(),
            jitter: self
                .policy
                .jitter
                .filter(|jitter| *jitter > Age::ZERO)
                .map(|jitter| jitter.to_string()),
        }
    }

    /// The error for a version the policy does not accept. `entry` is what the override note
    /// shows: the entry as it would read with the waiver.
    pub(super) fn refuse(&self, subject: &str, verdict: &Verdict, waived: &Dependency) -> DepError {
        let message = match verdict {
            Verdict::TooNew {
                age,
                required,
            } => format!("{} {subject} {}", self.name, self.too_new(*age, *required)),
            Verdict::Unknown(why) => {
                format!("{} {subject}'s age can't be checked: {why}", self.name)
            }
            Verdict::Allowed => format!("{} {subject} is allowed", self.name),
        };
        let mut waived = waived.clone();

        waived.min_release_age = Some("0".into());
        let how = if self.flag {
            "pass `--min-release-age 0`, which records this on its entry"
        } else {
            "add `min-release-age = \"0\"` to its entry"
        };
        let mut error = DepError::new(message).note(format!(
            "to accept it, {how}:\n{}",
            manifest::line(&self.name, &waived)
        ));

        if let Verdict::TooNew {
            age,
            required,
        } = verdict
        {
            error.held = Some(Box::new(self.held(subject, *age, *required)));
        }

        error
    }
}

/// The entry as `add` would write it for `pin`, for notes.
fn entry_for(base: &Dependency, pin: &Pin) -> Dependency {
    Dependency {
        tag: pin.tag.clone(),
        rev: pin.rev.clone(),
        version: pin.version.clone(),
        ..base.clone()
    }
}

/// The commit `ask` means among the remote's `tags`, among those the policy accepts.
fn pick(
    ctx: &mut Ctx,
    gate: &Gate,
    url: &RepoUrl,
    reading: &Reading,
    tags: &[RemoteTag],
    ask: Ask,
) -> Result<Pin> {
    let base = Dependency {
        tag: None,
        rev: None,
        version: None,
        ..gate.entry.clone()
    };

    match ask {
        Ask::Tag(tag) => {
            let found = tags
                .iter()
                .find(|t| t.name == tag)
                .ok_or_else(|| DepError::new(format!("{url} has no tag `{tag}`")))?;
            let pin = Pin {
                commit: found.commit.clone().into(),
                tag: Some(tag.to_string()),
                rev: None,
                version: None,
            };

            match gate.check(ctx, &tag, &found.commit) {
                Verdict::Allowed => Ok(pin),
                refused => Err(gate.refuse(&tag, &refused, &entry_for(&base, &pin))),
            }
        }
        Ask::Rev(rev) => {
            let pin = Pin {
                commit: Target::Rev(rev.clone()),
                tag: None,
                rev: Some(rev.as_str().to_string()),
                version: None,
            };

            if gate.active() {
                let why =
                    Verdict::Unknown("a commit has no release, so no recorded publish time".into());
                return Err(gate.refuse(&format!("rev {rev}"), &why, &entry_for(&base, &pin)));
            }

            Ok(pin)
        }
        Ask::Range(requirement) => {
            let text = requirement.as_str();
            let found = resolve::matching(reading, tags, Some(requirement.range()));

            if found.is_empty() {
                let all = resolve::matching(reading, tags, None);

                return Err(DepError::new(format!("no tag of {url} satisfies `{text}`"))
                    .note(newest_list(&all)));
            }

            let recorded = Dependency {
                version: Some(text.to_string()),
                ..base
            };

            accept_newest(ctx, gate, &found, &recorded, |newest| Pin {
                commit: newest.commit.clone().into(),
                tag: None,
                rev: None,
                version: Some(text.to_string()),
            })
        }
        Ask::Latest => {
            let found = resolve::matching(reading, tags, None);

            if !found.is_empty() {
                return accept_newest(ctx, gate, &found, &base, |newest| {
                    match resolve::recorded(reading, newest) {
                        Recorded::Version(range) => Pin {
                            commit: newest.commit.clone().into(),
                            tag: None,
                            rev: None,
                            version: Some(range),
                        },
                        Recorded::Tag(tag) => Pin {
                            commit: newest.commit.clone().into(),
                            tag: Some(tag),
                            rev: None,
                            version: None,
                        },
                    }
                });
            }

            if !tags.is_empty() {
                let _ = writeln!(
                    ctx.err,
                    "{}",
                    ctx.view.warning(&format!(
                        "{url} has {} but none read as {} versions, so the default branch's commit is pinned\nnote: pin a tag with `@<tag>`, or pass --tag-prefix or --scheme",
                        plural(tags.len(), "tag"),
                        scheme_name(reading)
                    ))
                );
            }

            let head = ctx.git.remote_head(url)?;
            let pin = Pin {
                rev: Some(short(&head).to_string()),
                commit: head.into(),
                tag: None,
                version: None,
            };

            if gate.active() {
                let why =
                    Verdict::Unknown("a commit has no release, so no recorded publish time".into());
                let subject = format!("rev {}", short(&pin.commit));

                return Err(gate.refuse(&subject, &why, &entry_for(&base, &pin)));
            }

            Ok(pin)
        }
    }
}

/// The newest of `found` (newest first) that the policy accepts. A version that is too new is
/// skipped for an older one, with a note naming the newest skipped and why; one whose age
/// cannot be checked stops the search.
pub(super) fn accept_newest(
    ctx: &mut Ctx,
    gate: &Gate,
    found: &[Tagged],
    waived: &Dependency,
    shape: impl Fn(&Tagged) -> Pin,
) -> Result<Pin> {
    let mut newest_refusal: Option<(String, Verdict)> = None;

    for candidate in found {
        match gate.check(ctx, &candidate.tag, &candidate.commit) {
            Verdict::Allowed => {
                if let Some((
                    tag,
                    Verdict::TooNew {
                        age,
                        required,
                    },
                )) = &newest_refusal
                {
                    ctx.held.push(gate.held(tag, *age, *required));
                }

                return Ok(shape(candidate));
            }
            Verdict::Unknown(why) => {
                return Err(gate.refuse(&candidate.tag, &Verdict::Unknown(why), waived));
            }
            too_new @ Verdict::TooNew {
                ..
            } => {
                newest_refusal.get_or_insert((candidate.tag.clone(), too_new));
            }
        }
    }

    let (tag, verdict) = newest_refusal.expect("candidates were given");
    Err(gate.refuse(&tag, &verdict, waived))
}

fn plural(n: usize, word: &str) -> String {
    format!(
        "{n} {word}{}",
        if n == 1 {
            ""
        } else {
            "s"
        }
    )
}

fn scheme_name(reading: &Reading) -> &'static str {
    match reading.scheme {
        super::version::Scheme::Semver => "semver",
        super::version::Scheme::Calendar => "calendar",
        super::version::Scheme::Integer => "integer",
    }
}

pub(super) struct AddOptions {
    pub name: Option<String>,
    pub module: Option<String>,
    pub scheme: Option<Scheme>,
    pub tag_prefix: Option<String>,
    pub min_release_age: Option<String>,
}

fn add(
    ctx: &mut Ctx,
    project: &mut Project,
    cwd: &Path,
    parsed: spec::Spec,
    options: AddOptions,
) -> Result<()> {
    let AddOptions {
        min_release_age,
        name,
        module,
        scheme,
        tag_prefix,
    } = options;
    let member = parsed.module.clone();

    if member.is_some() && (name.is_some() || module.is_some()) {
        return Err(DepError::new(
            "`repo#Module` names the module and its folder, so --name and --module do not apply",
        ));
    }

    // A relative local path is read from where the user typed it, once.
    let source = parsed.git.resolved(cwd);
    let url = source.url();
    // A module of a workspace repository is imported by its package name, and every module of
    // one repository lives in the one submodule named for the repository.
    let explicit = name.is_some() || member.is_some();
    let name = member.clone().or(name).unwrap_or_else(|| source.name());

    // A nested module (`Extensions/Toml`) is imported by its path below its module root.
    let nested = member.is_some() && name.contains('/');

    if name.is_empty()
        || name.contains('\\')
        || (name.contains('/') && !nested)
        || name
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(
            DepError::new(format!("`{name}` is not a usable dependency name"))
                .note("pass one with --name"),
        );
    }

    spec::refuse_reserved(&name, member.as_ref().map(|_| source.name()).as_deref())?;

    if project.config.dependencies.contains_key(&name) {
        return Err(DepError::new(format!("`{name}` is already a dependency")));
    }

    let path = SubPath::parse(&format!(
        "modules/{}",
        member.as_ref().map_or(name.clone(), |_| source.name())
    ))
    .map_err(DepError::new)?;
    let known = ctx.git.submodules(&project.dir)?;
    // Another module of this repository is already checked out there.
    let joining = member.is_some()
        && project.config.dependencies.iter().any(|(other, entry)| {
            path_of(other, entry).is_ok_and(|own| own == path)
                && source_of(entry).is_ok_and(|own| own.same_repo(&source))
        });

    if !joining && known.iter().any(|s| s.path == path) {
        return Err(DepError::new(format!("{path} is already a submodule"))
            .note("`jacket dep init` adopts existing submodules"));
    }

    let full = project.dir.join(&path);
    let vendored =
        !joining && full.exists() && full.read_dir().is_ok_and(|mut d| d.next().is_some());

    if vendored && !explicit {
        return Err(
            DepError::new(format!("{path} already exists and is not a submodule")).note(format!(
                "to replace that copy with a pinned submodule, pass --name {name}"
            )),
        );
    }

    let tags = ctx.git.remote_tags(&url)?;
    // A repository that tags its modules separately (`Foo-v1.2.0`) is read by that prefix; one
    // that tags the whole repository is read as any other.
    let tag_prefix = tag_prefix.or_else(|| {
        member
            .as_ref()
            .map(|member| format!("{member}-"))
            .filter(|prefix| {
                tags.iter()
                    .any(|t| t.name.as_str().starts_with(prefix.as_str()))
            })
    });
    let mut entry = Dependency {
        git: source.to_string(),
        scheme: scheme.map(|s| s.name().to_string()),
        tag_prefix,
        path: member.is_some().then(|| path.to_string()),
        module,
        min_release_age,
        ..Dependency::default()
    };
    let reading = Reading::of(&entry)?;

    // The seed is part of the policy: it is chosen before any wait is worked out and written
    // with the entry, so the waits `add` prints are the ones every later command works out.
    let seed = project
        .config
        .resolver
        .seed
        .clone()
        .unwrap_or_else(fresh_seed);
    let resolver = jacket_config::Resolver {
        seed: Some(seed.clone()),
        ..project.config.resolver.clone()
    };
    let gate = Gate::from_resolver(&resolver, &name, &entry, &url)?.with_flag();
    // A module joining a checkout is pinned at the commit already there: only the releases on
    // that commit are candidates.
    let (tags, shared_head) = if joining {
        let head = ctx.git.head(&project.dir, &path)?;
        let here: Vec<RemoteTag> = tags.into_iter().filter(|t| t.commit == head).collect();

        (here, Some(head))
    } else {
        (tags, None)
    };
    let ask = resolve::classify(&reading, &tags, parsed.at.as_ref())?;

    if let Some(head) = &shared_head {
        let released = match &ask {
            Ask::Tag(tag) => tags.iter().any(|t| &t.name == tag),
            Ask::Range(requirement) => {
                !resolve::matching(&reading, &tags, Some(requirement.range())).is_empty()
            }
            Ask::Latest => !resolve::matching(&reading, &tags, None).is_empty(),
            Ask::Rev(rev) => head.starts_with(rev),
        };

        if !released {
            return Err(DepError::new(format!(
                "no release of {name} is at {path}'s commit {}",
                short(head)
            ))
            .note(format!(
                "modules of one repository share one commit: tag {name}'s release on it, or move them together with `jacket dep update`"
            )));
        }
    }

    let pin = match pick(ctx, &gate, &url, &reading, &tags, ask) {
        Ok(pin) => pin,
        Err(error) => {
            // A refusal for age prints a wait worked out with the new seed, so the seed is kept
            // for the commands that follow; nothing else changes.
            if error.too_new() && project.config.resolver.seed.is_none() {
                project.save(manifest::set_seed(&project.text, &seed))?;
            }

            return Err(error);
        }
    };
    // Everything that can fail without changing anything has been asked; now the tree changes.
    let undo = Snapshot::take(ctx, project)?;

    if vendored {
        ctx.git
            .remove_tree(&project.dir, &path)
            .map_err(|e| DepError::new(format!("{path} already exists: {e}")))?;
    }

    if !joining && let Err(error) = ctx.git.add(&project.dir, &url, &path, &pin.commit) {
        return Err(undone(ctx, project, &undo, vendored, error));
    }

    entry.tag.clone_from(&pin.tag);
    entry.rev.clone_from(&pin.rev);
    entry.version.clone_from(&pin.version);
    let tag_now = match pin.tag.clone() {
        Some(tag) => Some(tag),
        None => match ctx.git.head(&project.dir, &path) {
            Ok(head) => resolved_tag(ctx.git, project, &entry, &path, &head),
            Err(error) => return Err(undone(ctx, project, &undo, vendored, error)),
        },
    };
    let found = match inspect(
        ctx,
        project,
        &name,
        explicit,
        &path,
        Wanted {
            module: entry.module.as_deref(),
            member: member.as_deref(),
        },
        tag_now.as_deref(),
    ) {
        Ok(found) => found,
        // Nothing is left behind by a dependency that cannot be used.
        Err(error) => return Err(undone(ctx, project, &undo, vendored, error)),
    };
    let (name, path) = (found.name, found.path);

    entry.module = found.module;

    if project.config.dependencies.contains_key(&name) {
        let error = DepError::new(format!("`{name}` is already a dependency"));
        return Err(undone(ctx, project, &undo, vendored, error));
    }

    if member.is_none() && path.as_str() != format!("modules/{name}") {
        entry.path = Some(path.to_string());
    }

    let mut text = match manifest::set_dependency(&project.text, project.table, &name, &entry) {
        Ok(text) => text,
        Err(error) => {
            return Err(undone(ctx, project, &undo, vendored, DepError::new(error)));
        }
    };

    if project.config.resolver.seed.is_none() {
        text = manifest::set_seed(&text, &seed);
    }

    if let Err(error) = project.save(text) {
        return Err(undone(ctx, project, &undo, vendored, error));
    }

    let head = match ctx.git.head(&project.dir, &path) {
        Ok(head) => head,
        Err(error) => return Err(undone(ctx, project, &undo, vendored, error)),
    };
    let shown = resolved_tag(ctx.git, project, &entry, &path, &head)
        .or_else(|| entry.tag.clone())
        .unwrap_or_else(|| format!("rev {}", short(&head)));

    // Sharing can add or move other copies; all of them go if it fails.
    if let Err(error) = dedupe::run(ctx, project, false)
        .and_then(|()| dedupe::checkout_nested(ctx, project))
        .and_then(|()| bindings::solve(ctx, project, false))
    {
        return Err(undone(ctx, project, &undo, vendored, error));
    }

    let view = ctx.view;
    let version = match entry.version.as_deref() {
        Some(range) => format!("{shown}  {}", view.dim(range)),
        None => shown,
    };
    let mut lines = vec![
        view.header(&name, &url.shown()),
        view.info("version", &version),
        view.info("commit", short(&head)),
        view.info("path", path.as_str()),
    ];

    lines.extend(extras(ctx, NARROW));
    lines.push(view.ok(&format!("added {name}")));
    show(ctx, &lines);
    Ok(())
}

/// Undoes a half-made `add`: everything is put back as `before` took it, and a vendored copy
/// that was replaced is named. Returns `error` with a note for each step that could not be undone.
fn undone(
    ctx: &mut Ctx,
    project: &mut Project,
    before: &Snapshot,
    vendored: bool,
    error: DepError,
) -> DepError {
    let mut error = before.restore(ctx, project, error);

    if vendored {
        error = error.note(
            "the copy that was replaced was removed; restore it with `git checkout HEAD -- <path>`",
        );
    }

    error
}

fn remove(ctx: &mut Ctx, project: &mut Project, name: &str) -> Result<()> {
    let Some(entry) = project.config.dependencies.get(name) else {
        return Err(DepError::new(format!("`{name}` is not a dependency")));
    };

    if entry.shared {
        return Err(
            DepError::new(format!("{name} is shared: other dependencies need it"))
                .note("it is removed with the last of them"),
        );
    }

    let takers: Vec<String> = super::check::inherited(project)?
        .into_iter()
        .filter(|(_, taken)| taken == name)
        .map(|(file, _)| file)
        .collect();

    if !takers.is_empty() {
        return Err(DepError::new(format!(
            "{name} stays while the workspace's packages take it: {}",
            takers.join(", ")
        ))
        .note(format!(
            "delete the `{name} = {{ workspace = true }}` line there, then remove it again"
        )));
    }

    if bindings::is(entry) {
        return bindings::remove(ctx, project, name);
    }

    let path = path_of(name, entry)?;
    let known = ctx.git.submodules(&project.dir)?;
    // Other modules of the same repository keep using the submodule.
    let siblings = project
        .config
        .dependencies
        .iter()
        .filter(|(_, e)| !bindings::is(e))
        .filter(|(other, e)| other.as_str() != name && path_of(other, e).is_ok_and(|p| p == path))
        .count();
    let before = Snapshot::take(ctx, project)?;
    let (text, found) = manifest::remove_dependency(&project.text, project.table, name);

    if !found {
        return Err(DepError::new(format!(
            "`{name}` is not written as a `{name} = ...` line in jacket.toml, so it cannot be removed from it"
        ))
        .note("write it as one `name = { ... }` line under its table, then remove it again"));
    }

    project.save(text)?;
    // The entry stays until the submodule is gone, and a package that cannot be shared without it
    // brings both back.
    let result = (|| {
        if siblings == 0 && known.iter().any(|s| s.path == path) {
            ctx.git.remove(&project.dir, &path)?;
        }

        dedupe::run(ctx, project, false)?;
        bindings::solve(ctx, project, false)
    })();

    if let Err(error) = result {
        return Err(before.restore(ctx, project, error));
    }

    let view = ctx.view;
    let mut lines = vec![view.header(name, path.as_str())];

    if siblings > 0 {
        lines.push(view.info("kept", "the other modules of its repository still use it"));
    }

    lines.extend(extras(ctx, NARROW));
    lines.push(view.ok(&format!("removed {name}")));
    show(ctx, &lines);
    Ok(())
}

/// The tag pointing at `commit` that names the resolved version.
pub(super) fn resolved_tag(
    git: &dyn Git,
    project: &Project,
    entry: &Dependency,
    path: &SubPath,
    commit: &CommitId,
) -> Option<String> {
    let tags = git.tags_at(&project.dir, path, commit).ok()?;
    let reading = Reading::of(entry).ok()?;

    resolve::resolved(&reading, &tags).map(ToString::to_string)
}

pub(super) fn moved(name: &str, tag: &str, remote: &CommitId, pinned: &CommitId) -> DepError {
    DepError::new(format!(
        "tag {tag} of {name} has moved: the remote has it at {}, the pin is {}",
        short(remote),
        short(pinned)
    ))
    .note("a tag should never be rewritten; ask the maintainer, or pin a commit with `rev`")
}

/// One dependency's move, decided before anything changes.
struct Planned {
    name: String,
    entry: Dependency,
    path: SubPath,
    next: Pin,
}

/// Moves one dependency to its planned commit and records it; returns what to say.
/// Moves one dependency to its planned commit; the result row's text: `v1.2.0 → v1.2.1  233e2c4`.
fn apply(ctx: &mut Ctx, project: &mut Project, plan: &Planned, keep_range: bool) -> Result<String> {
    let Planned {
        name,
        entry,
        path,
        next,
        ..
    } = plan;

    let was = ctx.git.head(&project.dir, path).ok().map(|head| {
        resolved_tag(ctx.git, project, entry, path, &head)
            .unwrap_or_else(|| format!("rev {}", short(&head)))
    });

    ctx.git.move_to(&project.dir, path, &next.commit)?;
    let manifest = package::read(&path.under(&project.dir))
        .map_err(|why| DepError::new(format!("{name}: {why}")))?
        .unwrap_or_default();

    package::check_jacket_version(&manifest.package, env!("CARGO_PKG_VERSION"))
        .map_err(|why| DepError::new(format!("{name}: {why}")))?;
    let updated = Dependency {
        tag: next.tag.clone(),
        rev: next.rev.clone(),
        version: next.version.clone().or_else(|| {
            // A range stays as the user wrote it.
            entry.version.clone().filter(|_| keep_range)
        }),
        ..entry.clone()
    };
    let text = manifest::set_dependency(&project.text, project.table, name, &updated)
        .map_err(DepError::new)?;

    project.save(text)?;
    let head = ctx.git.head(&project.dir, path)?;
    let now = resolved_tag(ctx.git, project, &updated, path, &head)
        .unwrap_or_else(|| format!("rev {}", short(&head)));

    let view = ctx.view;
    let moved = match was {
        Some(was) if was != now => format!("{was} {} {now}", view.dim(view.glyph(Glyph::Arrow))),
        _ => now,
    };

    Ok(format!("{moved}  {}", view.dim(short(&head))))
}

fn update(
    ctx: &mut Ctx,
    project: &mut Project,
    only: Option<&str>,
    to: Option<At>,
    min_release_age: Option<String>,
) -> Result<()> {
    let names: Vec<String> = match only {
        Some(name)
            if project
                .config
                .dependencies
                .get(name)
                .is_some_and(|e| e.shared) =>
        {
            return Err(DepError::new(format!(
                "{name} is shared: its version follows the packages that need it"
            ))
            .note("update those, or `jacket dep update` to move every shared version"));
        }
        Some(name) if project.config.dependencies.contains_key(name) => vec![name.to_string()],
        Some(name) => return Err(DepError::new(format!("`{name}` is not a dependency"))),
        None => project
            .config
            .dependencies
            .iter()
            .filter(|(_, e)| !e.shared)
            .map(|(name, _)| name.clone())
            .collect(),
    };

    if to.is_some() && names.len() != 1 {
        return Err(DepError::new("--to needs one dependency name"));
    }

    let (libraries, mut names): (Vec<String>, Vec<String>) = names
        .into_iter()
        .partition(|name| bindings::is(&project.config.dependencies[name]));
    // Modules of one repository share a checkout, so they move together.

    for name in names.clone() {
        let path = path_of(&name, &project.config.dependencies[&name])?;

        for (other, entry) in project.submodule_entries() {
            if !entry.shared && !names.contains(other) && path_of(other, entry)? == path {
                names.push(other.clone());
            }
        }
    }

    let known = ctx.git.submodules(&project.dir)?;
    let mut gates = Vec::new();

    // `--min-release-age` is for the one named dependency; the entry as it will be written.
    let with_flag = |entry: &Dependency| Dependency {
        min_release_age: min_release_age
            .clone()
            .or_else(|| entry.min_release_age.clone()),
        ..entry.clone()
    };

    let checked = names.clone();

    for name in &names {
        let entry = with_flag(&project.config.dependencies[name]);

        gates.push(Gate::new(project, name, &entry, &url_of(project, &entry)?)?.with_flag());
    }

    let repos: Vec<Repo> = gates
        .iter()
        .filter(|g| g.active() && !matches!(Asked::of(&g.entry), Ok(Asked::Tag(_))))
        .filter_map(|g| g.repo.clone())
        .collect();

    forge::prefetch(ctx.forge, ctx.cache, &repos);
    let mut plans: Vec<Planned> = Vec::new();
    // What happened to each dependency, in the order the rows print.
    let mut outcomes: Vec<(String, String)> = Vec::new();
    let view = ctx.view;
    // Entries that stay where they are but take a new `min-release-age`.
    let mut recorded: Vec<(String, Dependency)> = Vec::new();

    for (name, gate) in names.into_iter().zip(gates) {
        let entry = with_flag(&project.config.dependencies[&name]);
        let path = path_of(&name, &entry)?;
        let url = url_of(project, &entry)?;
        let reading = Reading::of(&entry)?;
        let asked = Asked::of(&entry).map_err(|e| DepError::new(format!("{name}: {e}")))?;
        let pinned = known
            .iter()
            .find(|s| s.path == path)
            .map(|s| s.commit.clone());
        let tags = ctx.git.remote_tags(&url)?;
        // The tag the pin stands on must still point at the pinned commit.
        let named = match &asked {
            Asked::Tag(tag) => Some(tag.to_string()),
            _ => None,
        };

        if let (Some(pinned), true) = (&pinned, ctx.git.initialised(&project.dir, &path)?)
            && let Some(tag) = named
                .clone()
                .or_else(|| resolved_tag(ctx.git, project, &entry, &path, pinned))
        {
            match tags.iter().find(|t| t.name.as_str() == tag) {
                Some(t) if &t.commit != pinned => {
                    return Err(moved(&name, &tag, &t.commit, pinned));
                }
                None if named.is_some() => {
                    return Err(DepError::new(format!(
                        "{name}: the remote no longer has tag {tag}"
                    )));
                }
                _ => {}
            }
        }

        let flagged = min_release_age.is_some()
            && entry.min_release_age != project.config.dependencies[&name].min_release_age;
        let ask = match (&to, &asked) {
            (Some(at), _) => resolve::classify(&reading, &tags, Some(at))?,
            (None, Asked::Tag(tag)) => {
                if flagged {
                    recorded.push((name.clone(), entry.clone()));
                }

                outcomes.push((
                    name,
                    format!("pinned to {tag}  {}", view.dim("use --to to change it")),
                ));

                continue;
            }
            (None, Asked::Range(requirement)) => Ask::Range(requirement.clone()),
            (None, Asked::Rev(_) | Asked::Unpinned) => Ask::Latest,
        };
        let next = match (&ask, &asked) {
            // A commit-pinned entry follows the default branch.
            (Ask::Latest, Asked::Rev(_)) => {
                let head = ctx.git.remote_head(&url)?;
                let pin = Pin {
                    rev: Some(short(&head).to_string()),
                    commit: head.into(),
                    tag: None,
                    version: None,
                };

                if gate.active() {
                    let why = Verdict::Unknown(
                        "a commit has no release, so no recorded publish time".into(),
                    );
                    let subject = format!("rev {}", short(&pin.commit));

                    return Err(gate.refuse(&subject, &why, &entry_for(&entry, &pin)));
                }

                pin
            }
            _ => match pick(ctx, &gate, &url, &reading, &tags, ask) {
                Ok(pin) => pin,
                // Newer versions exist but are not old enough yet: the pin stays. A version the
                // user named is refused instead, with the override.
                Err(error) if error.too_new() && pinned.is_some() && to.is_none() => {
                    if flagged {
                        recorded.push((name.clone(), entry.clone()));
                    }

                    ctx.held.extend(error.held.map(|held| *held));
                    outcomes.push((name, view.dim("stays at its pin")));

                    continue;
                }
                Err(error) => return Err(error),
            },
        };

        if pinned.as_ref().map(CommitId::as_str) == Some(next.commit.as_str()) {
            if flagged {
                recorded.push((name.clone(), entry.clone()));
            }

            outcomes.push((name, view.dim("up to date")));

            continue;
        }

        plans.push(Planned {
            name,
            entry,
            path,
            next,
        });
    }

    // Modules sharing a checkout must land on one commit, moved or not.
    let mut landing: Vec<(String, SubPath, String)> = Vec::new();

    for name in &checked {
        let path = path_of(name, &project.config.dependencies[name])?;
        let commit = plans
            .iter()
            .find(|plan| &plan.name == name)
            .map(|plan| plan.next.commit.as_str().to_string())
            .or_else(|| {
                known
                    .iter()
                    .find(|s| s.path == path)
                    .map(|s| s.commit.as_str().to_string())
            });

        if let Some(commit) = commit {
            if let Some((other, _, there)) = landing.iter().find(|(_, p, there)| {
                *p == path && !(there.starts_with(&commit) || commit.starts_with(there.as_str()))
            }) {
                return Err(DepError::new(format!(
                    "{other} and {name} share {path} but would land on different commits ({} and {})",
                    short(there),
                    short(&commit)
                ))
                .note("modules of one repository share one commit: tag their releases on the same commit"));
            }

            landing.push((name.clone(), path, commit));
        }
    }

    // Every remote has been asked and every version chosen; only now does anything change.
    let before = Snapshot::take(ctx, project)?;
    let mut moved = 0;
    let result = (|| {
        for plan in &plans {
            outcomes.push((plan.name.clone(), apply(ctx, project, plan, to.is_none())?));
            moved += 1;
        }

        for (name, entry) in &recorded {
            let text = manifest::set_dependency(&project.text, project.table, name, entry)
                .map_err(DepError::new)?;

            project.save(text)?;
            outcomes.push((
                name.clone(),
                format!(
                    "recorded min-release-age = {}",
                    entry.min_release_age.as_deref().unwrap_or("")
                ),
            ));
        }

        for name in &libraries {
            let (text, changed) =
                bindings::update(ctx, project, name, to.as_ref(), min_release_age.as_deref())?;

            outcomes.push((name.clone(), text));
            moved += usize::from(changed);
        }

        dedupe::run(ctx, project, only.is_none())?;
        dedupe::checkout_nested(ctx, project)?;
        bindings::solve(ctx, project, only.is_none())
    })();

    if let Err(error) = result {
        return Err(before.restore(ctx, project, error));
    }

    let width = outcomes
        .iter()
        .map(|(name, _)| name.chars().count())
        .max()
        .unwrap_or(0)
        .max(NARROW);
    let meta = match only {
        Some(name) => name.to_string(),
        None => count(outcomes.len(), "dependency", "dependencies"),
    };
    let mut lines = vec![view.header("update", &meta)];

    for (name, text) in &outcomes {
        lines.push(view.row(name, text, width));

        let (mine, rest): (Vec<Held>, Vec<Held>) = std::mem::take(&mut ctx.held)
            .into_iter()
            .partition(|held| &held.name == name);

        ctx.held = rest;

        for held in mine {
            lines.extend(held.lines(view, "held back", width));
        }
    }

    lines.extend(extras(ctx, width));
    lines.push(view.ok(&if moved > 0 {
        format!("updated {}", count(moved, "dependency", "dependencies"))
    } else if recorded.is_empty() {
        "nothing to update".to_string()
    } else {
        "recorded min-release-age".to_string()
    }));
    show(ctx, &lines);
    Ok(())
}
