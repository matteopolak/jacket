//! How loud a warning is: the `-A`, `-W` and `-D` flags of `jaic` and `jailint` and the settings
//! that mirror them.
//!
//! A [`Level`] is `allow` (say nothing), `warn` (print it, the default) or `deny` (print it as an
//! error and fail). [`Levels`] is a list of flags, applied in the order they were written, where a
//! later flag wins. A flag names a code (`format-missing-argument`), or `warnings` (every
//! warning).
use std::path::Path;

use super::{Code, Diagnostic, Severity};
use crate::lints::{LintInfo, LintLevels, Owner, lints, resolve};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
/// How a warning is reported: not at all, as a warning, or as an error.
pub enum Level {
    Allow,
    Warn,
    Deny,
}

impl Level {
    /// The level spelled `allow`, `warn` or `deny`; `None` for any other text.
    pub fn parse(text: &str) -> Option<Level> {
        match text {
            "allow" => Some(Level::Allow),
            "warn" => Some(Level::Warn),
            "deny" => Some(Level::Deny),
            _ => None,
        }
    }

    /// The spelling [`Level::parse`] reads.
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Allow => "allow",
            Level::Warn => "warn",
            Level::Deny => "deny",
        }
    }
}

/// The levels the command line and the `[lint]` section of `jacket.toml` set for the rules and
/// warnings `jaic` makes.
///
/// A flag names a rule (by its name or a former one), a category, `compiler` (every warning the
/// compiler had before the registry) or `warnings` (everything `jaic` owns). Flags win over
/// `[[lint.overrides]]`, which win over `[lint.rules]`, which win over a rule's default.
#[derive(Clone, Debug, Default)]
pub struct Levels {
    lint: LintLevels,
}

impl Levels {
    /// The flags `(name, level)` in the order they were written. An unknown name, or a name that
    /// is an error (which `-A` and `-W` cannot soften), is refused with a message to show.
    pub fn parse(flags: &[(String, Level)]) -> Result<Levels, String> {
        let mut lint = LintLevels::default();

        for (name, level) in flags {
            if name == "warnings" {
                // Every rule `jaic` owns; a later flag wins over an earlier one, so each is set.
                for rule in lints().iter().filter(|r| r.owner == Owner::Jaic) {
                    lint.flags.insert(rule.name.to_owned(), *level);
                }

                continue;
            }

            match Code::parse(name) {
                Some(code) if code.severity() == Severity::Error && *level != Level::Deny => {
                    return Err(format!(
                        "`{name}` is an error, so it cannot be set to {}\nhelp: only warnings can be allowed or warned; `-D {name}` is already the case",
                        level.as_str()
                    ));
                }
                // An error code can only be denied, which it already is; a warning only `jailint`
                // makes (`lint-incomplete`) has nothing here to set.
                Some(code) if resolve(code.name()).is_none() => continue,
                _ => {}
            }

            lint.flag(name, *level).map_err(|_| unknown(name))?;
        }

        Ok(Levels {
            lint,
        })
    }

    /// These levels with the settings of a `[lint]` section under the flags.
    #[must_use]
    pub fn with_settings(mut self, settings: LintLevels) -> Levels {
        self.lint = LintLevels {
            flags: std::mem::take(&mut self.lint.flags),
            deny_warnings: self.lint.deny_warnings,
            ..settings
        };
        self
    }

    /// Whether a flag names the rule of `code`, so no setting can change its level.
    pub fn set_by_flag(&self, code: Code) -> bool {
        resolve(code.name()).is_none_or(|rule| self.lint.flags.contains_key(rule.name))
    }

    /// Whether a flag names the rule `name`, so no setting can change its level.
    pub fn set_by_name(&self, name: &str) -> bool {
        resolve(name).is_none_or(|rule| self.lint.flags.contains_key(rule.name))
    }

    /// Whether `rule` is on for some file (see `LintLevels::is_on_somewhere`).
    pub fn is_on_somewhere(&self, rule: &LintInfo) -> bool {
        self.lint.is_on_somewhere(rule)
    }

    /// Whether a level can depend on the file: some `[[lint.overrides]]` entry exists.
    pub fn has_overrides(&self) -> bool {
        !self.lint.overrides.is_empty()
    }

    /// The level of `rule` in the file at `path` (outside every override when `None`).
    pub fn level_of(&self, rule: &LintInfo, path: Option<&Path>) -> Level {
        self.lint.level(rule, path)
    }

    /// The level of `code`, for a warning in the file at `path`.
    pub fn level(&self, code: Code, path: Option<&Path>) -> Level {
        resolve(code.name()).map_or(Level::Warn, |rule| self.lint.level(rule, path))
    }

    /// `d` as the levels have it: `None` when it is allowed, an error when it is denied.
    pub fn apply(&self, d: Diagnostic) -> Option<Diagnostic> {
        self.apply_at(d, None)
    }

    /// [`Levels::apply`] for a warning in the file at `path`, which `[[lint.overrides]]` can
    /// set differently from the rest.
    pub fn apply_at(&self, mut d: Diagnostic, path: Option<&Path>) -> Option<Diagnostic> {
        if d.severity != Severity::Warning {
            return Some(d);
        }

        match self.level(d.code, path) {
            Level::Allow => None,
            Level::Warn => Some(d),
            Level::Deny => {
                d.severity = Severity::Error;
                Some(d)
            }
        }
    }
}

fn unknown(name: &str) -> String {
    let names = crate::lints::names().chain(["warnings"]);

    match crate::suggest::closest(name, names) {
        Some(near) => format!("unknown warning `{name}`\nhelp: did you mean `{near}`?"),
        None => format!(
            "unknown warning `{name}`\nhelp: `jacket explain` lists the codes; `warnings` names the group"
        ),
    }
}
