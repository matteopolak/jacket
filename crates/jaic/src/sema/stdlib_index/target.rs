//! Which operating systems a standard-library module declares a name for, read from its `#if OS`
//! and `#if CPU` branches and `#load`s, so the "import it" help offers only what the target has.
use std::path::{Path, PathBuf};

use super::super::FileSystem;
use crate::ast::{BinOp, Expr, ExprKind, ImportSource, ScopeKind, Stmt, StmtKind, UnOp};
use crate::fxhash::HashSet;
use crate::source::FileId;
use crate::target::{TargetCpu, TargetOs, cpu_name, os_name};

/// The systems a name is looked for on when the target does not have it.
const SYSTEMS: [TargetOs; 6] = [
    TargetOs::Linux,
    TargetOs::Windows,
    TargetOs::MacOS,
    TargetOs::IOS,
    TargetOs::Android,
    TargetOs::Wasm,
];

/// The systems that have `name` from the module at `entry` when the target does not: empty when
/// the target has it, or when no system's branches show it (the name may be made some other way).
pub(in crate::sema) fn only_elsewhere(
    fs: &dyn FileSystem,
    stdlib: &Path,
    entry: &Path,
    name: &str,
    os: TargetOs,
    cpu: TargetCpu,
) -> Vec<TargetOs> {
    let declares = |os: TargetOs| {
        let cpu = match os {
            TargetOs::Wasm => TargetCpu::Wasm,
            _ if cpu == TargetCpu::Wasm => TargetCpu::X64,
            _ => cpu,
        };
        let mut walk = Walk {
            fs,
            stdlib,
            name,
            os: os_name(os),
            cpu: cpu_name(cpu),
            seen: HashSet::default(),
            found: false,
            refused: false,
        };

        walk.file(entry);
        walk.found && !walk.refused
    };

    if declares(os) {
        return Vec::new();
    }

    SYSTEMS
        .into_iter()
        .filter(|&other| other != os && declares(other))
        .collect()
}

/// One reading of a module as one target would see it.
struct Walk<'a> {
    fs: &'a dyn FileSystem,
    stdlib: &'a Path,
    name: &'a str,
    os: &'static str,
    cpu: &'static str,
    seen: HashSet<PathBuf>,
    found: bool,
    /// An `#assert` of the module rejects this target.
    refused: bool,
}

impl Walk<'_> {
    fn file(&mut self, path: &Path) {
        if !self.seen.insert(path.to_path_buf()) {
            return;
        }

        let Some(bytes) = self.fs.read(path) else {
            return;
        };
        let text = String::from_utf8_lossy(&bytes);
        let Ok(file) = crate::parser::parse_file(FileId(u32::MAX), &text) else {
            return;
        };

        self.stmts(path, &file.stmts, &mut true);
    }

    fn stmts(&mut self, path: &Path, stmts: &[Stmt], exported: &mut bool) {
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Scope(kind) => *exported = *kind == ScopeKind::Export,
                StmtKind::Decl(decl) => {
                    self.found |=
                        *exported && decl.names.iter().any(|n| n.name.as_str() == self.name);
                }
                StmtKind::Assert(assert) => {
                    // A layout check asks nothing about the target and is parsed on demand.
                    if assert.cond.measured_type().is_none() {
                        self.refused |= self.holds(&assert.cond) == Some(false);
                    }
                }
                StmtKind::StaticIf(branch) => {
                    let holds = self.holds(&branch.cond);

                    // A condition on something else than the target may go either way.
                    if holds != Some(false) {
                        self.stmts(path, &branch.then_branch, &mut exported.clone());
                    }

                    if holds != Some(true) {
                        self.stmts(path, &branch.else_branch, &mut exported.clone());
                    }
                }
                StmtKind::StaticSwitch(switch) => {
                    for case in &switch.cases {
                        self.stmts(path, &case.body, &mut exported.clone());
                    }
                }
                StmtKind::Load {
                    path: loaded, ..
                } => {
                    if let Some(folder) = path.parent() {
                        self.file(&folder.join(&**loaded));
                    }
                }
                StmtKind::Import(import) if *exported => {
                    if let Some(named) = &import.name {
                        self.found |= named.name.as_str() == self.name;
                    }

                    if import.using.is_some()
                        && let ImportSource::Module(module) = &import.source
                        && module.starts_with("internal/")
                    {
                        let folder = self.stdlib.join(&**module);
                        let entry = if self.fs.is_dir(&folder) {
                            crate::paths::module_entry(&folder)
                        } else {
                            crate::paths::module_file(&folder)
                        };

                        self.file(&entry);
                    }
                }
                _ => {}
            }
        }
    }

    /// Whether `cond` is true for this target; `None` when it asks about anything else.
    fn holds(&self, cond: &Expr) -> Option<bool> {
        match &cond.kind {
            ExprKind::Bool(value) => Some(*value),
            ExprKind::Unary(UnOp::Not, inner) => self.holds(inner).map(|v| !v),
            ExprKind::Binary(BinOp::And, a, b) => match (self.holds(a), self.holds(b)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            ExprKind::Binary(BinOp::Or, a, b) => match (self.holds(a), self.holds(b)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            ExprKind::Binary(op @ (BinOp::Eq | BinOp::Ne), a, b) => {
                let ExprKind::Ident(asked, _) = &a.kind else {
                    return None;
                };
                let ExprKind::InferredMember(member) = &b.kind else {
                    return None;
                };
                let actual = match asked.as_str() {
                    "OS" => self.os,
                    "CPU" => self.cpu,
                    _ => return None,
                };

                Some(member.name.as_str().eq_ignore_ascii_case(actual) == (*op == BinOp::Eq))
            }
            _ => None,
        }
    }
}
