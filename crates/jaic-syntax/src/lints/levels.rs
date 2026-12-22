//! The level of a rule: `allow`, `warn` or `deny`, from its default, its category, the `[lint]`
//! section of `jacket.toml` and the command line.
//!
//! One resolver answers for every tool, so `jaic`, `jailint` and the language server agree. The
//! order, from the one that wins: a flag (`-A`, `-W`, `-D`) naming the rule, the last
//! `[[lint.overrides]]` entry that matches the file and names the rule or its category,
//! `[lint.rules]`, then the rule's default. A rule's own name beats its category's.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use jacket_config::{Lint, PathPattern};

use super::{Category, LintInfo, RETIRED, lints, resolve};
use crate::diagnostics::Level;
use crate::fxhash::HashMap;

/// The name that sets every compiler warning at once.
pub const COMPILER: &str = "compiler";

/// Rule levels for the files matching some globs (`[[lint.overrides]]`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Override {
    /// Patterns relative to the config's `root`.
    pub paths: Vec<PathPattern>,
    /// Levels by rule or category name; a rule's own entry wins over its category's.
    pub levels: HashMap<String, Level>,
}

/// The levels one `[lint]` section sets, with the command-line levels on top.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LintLevels {
    /// Levels set for rules and categories (by name); a rule's own entry wins over its
    /// category's, and anything unset keeps its default.
    pub rules: HashMap<String, Level>,
    /// Levels for the files under some paths, in file order: a later match wins, and any match
    /// wins over `rules`.
    pub overrides: Vec<Override>,
    /// Levels given on the command line (`-A`, `-W`, `-D`), by rule: they win over everything.
    pub flags: HashMap<String, Level>,
    /// Warnings become errors (`-D warnings`).
    pub deny_warnings: bool,
    /// The directory override patterns are relative to.
    pub root: PathBuf,
}

/// The names a level can be set for: rules (current and former names), categories, compiler
/// warnings and `compiler`.
pub fn names() -> impl Iterator<Item = &'static str> {
    lints()
        .iter()
        .flat_map(|l| std::iter::once(l.name).chain(l.former.iter().copied()))
        .chain(Category::ALL.map(Category::as_str))
        .chain([COMPILER])
}

impl LintLevels {
    /// The levels of a `[lint]` section whose paths are relative to `root`. An unknown rule or
    /// level is an error with a message to show.
    pub fn from_lint(lint: &Lint, root: &Path) -> Result<LintLevels, String> {
        let mut out = LintLevels {
            root: root.to_path_buf(),
            rules: parse_rules(&lint.rules)?,
            ..LintLevels::default()
        };

        for o in &lint.overrides {
            if o.paths.is_empty() {
                return Err("a `[[lint.overrides]]` entry has no `paths`".into());
            }

            out.overrides.push(Override {
                paths: o.paths.clone(),
                levels: parse_rules(&o.rules)?,
            });
        }

        Ok(out)
    }

    /// The level of `rule` in the file at `path` (outside every override when `None`).
    pub fn level(&self, rule: &LintInfo, path: Option<&Path>) -> Level {
        let group = if rule.compiler {
            COMPILER
        } else {
            rule.category.as_str()
        };

        self.level_of(&[rule.name, group], path, rule.default)
    }

    /// Whether `rule` is on for some file: on outside every override, or on in one that names
    /// it or its group. A flag naming the rule decides it for every file.
    pub fn is_on_somewhere(&self, rule: &LintInfo) -> bool {
        if self.level(rule, None) != Level::Allow {
            return true;
        }

        if self.flags.contains_key(rule.name) {
            return false;
        }

        let group = if rule.compiler {
            COMPILER
        } else {
            rule.category.as_str()
        };

        self.overrides.iter().any(|o| {
            [rule.name, group]
                .iter()
                .find_map(|n| o.levels.get(*n))
                .is_some_and(|&l| l != Level::Allow)
        })
    }

    /// The level of what `names` name, the most specific first: a flag naming the first (the
    /// command line sets each member of a group), else the last override matching `path` that
    /// names any, else the settings, else `default`. `-D warnings` makes a warning an error.
    fn level_of(&self, names: &[&str], path: Option<&Path>, default: Level) -> Level {
        let name = names[0];
        let named =
            |levels: &HashMap<String, Level>| names.iter().find_map(|n| levels.get(*n)).copied();
        let overridden = path.and_then(|path| {
            let text = jacket_config::relative_text(path, &self.root);

            self.overrides
                .iter()
                .rev()
                .filter(|o| o.paths.iter().any(|p| p.is_match(&text)))
                .find_map(|o| named(&o.levels))
        });
        let level = self
            .flags
            .get(name)
            .copied()
            .or(overridden)
            .or_else(|| named(&self.rules))
            .unwrap_or(default);

        if self.deny_warnings && level == Level::Warn {
            Level::Deny
        } else {
            level
        }
    }

    /// Applies one command-line flag. `name` is a rule, a category, `compiler`, `all` (every rule
    /// that is not a compiler warning) or `warnings` (which only `-D` accepts). A later flag wins,
    /// so a group sets each of its members rather than sitting under them.
    pub fn flag(&mut self, name: &str, level: Level) -> Result<(), String> {
        if name == "warnings" && level == Level::Deny {
            self.deny_warnings = true;
        } else if name == "all" {
            for rule in lints().iter().filter(|r| !r.compiler) {
                self.flags.insert(rule.name.to_owned(), level);
            }
        } else if let Some(category) = Category::parse(name) {
            for rule in lints()
                .iter()
                .filter(|r| !r.compiler && r.category == category)
            {
                self.flags.insert(rule.name.to_owned(), level);
            }
        } else if name == COMPILER {
            for rule in lints().iter().filter(|r| r.compiler) {
                self.flags.insert(rule.name.to_owned(), level);
            }
        } else if let Some(rule) = resolve(name) {
            self.flags.insert(rule.name.to_owned(), level);
        } else if !RETIRED.contains(&name) {
            return Err(unknown(name));
        }

        Ok(())
    }
}

/// The check of `[lint]` for a tool that reads only its levels: every rule, category and level
/// name must exist, whichever tool owns the rule. `jaic` passes it to
/// `jacket_config::load_checked`; `jailint` checks its other settings as well.
pub const CHECKS: &[jacket_config::Check] = &[check_levels];

fn check_levels(config: &jacket_config::Config, dir: &Path) -> Result<(), String> {
    LintLevels::from_lint(&config.lint, dir).map(|_| ())
}

/// The message for a name that is no rule, category or group.
pub(super) fn unknown(name: &str) -> String {
    let help = match crate::suggest::closest(name, names()) {
        Some(near) => format!("did you mean `{near}`? `jailint --list` lists the rules"),
        None => "`jailint --list` lists the rules".to_string(),
    };

    format!("unknown rule `{name}`\nhelp: {help}")
}

/// Checked levels of a `rules` table; a former name is stored under the rule's current one.
fn parse_rules(rules: &BTreeMap<String, String>) -> Result<HashMap<String, Level>, String> {
    let mut out = HashMap::default();

    for (rule, level) in rules {
        let current = if Category::parse(rule).is_some() || rule == COMPILER {
            rule.as_str()
        } else if let Some(info) = resolve(rule) {
            info.name
        } else if RETIRED.contains(&rule.as_str()) {
            continue;
        } else {
            return Err(unknown(rule));
        };
        let level = Level::parse(level).ok_or_else(|| {
            format!(
                "unknown level \"{level}\" for `{rule}`\nhelp: use \"allow\", \"warn\" or \"deny\""
            )
        })?;

        out.insert(current.to_owned(), level);
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(text: &str) -> Result<LintLevels, String> {
        let parsed = jacket_config::parse(text)?;

        LintLevels::from_lint(&parsed.lint, Path::new("/r"))
    }

    #[test]
    fn a_rule_the_other_tool_owns_is_accepted_by_name() {
        let set = levels("[lint.rules]\nfloat_equality = \"deny\"\nunused_variable = \"allow\"\n")
            .unwrap();
        let rule = super::super::lint("float_equality").unwrap();

        assert_eq!(set.level(rule, None), Level::Deny);
        assert!(levels("[lint.rules]\nfloat_equalty = \"deny\"\n").is_err());
    }

    #[test]
    fn a_former_name_sets_the_rule_it_became() {
        let set = levels("[lint.rules]\ndeprecated-use = \"deny\"\n").unwrap();
        let rule = super::super::lint("deprecated_use").unwrap();

        assert_eq!(set.level(rule, None), Level::Deny);
    }

    #[test]
    fn flags_win_and_a_group_flag_sets_its_members() {
        let mut set = levels("[lint.rules]\nfloat_equality = \"deny\"\n").unwrap();
        let float = super::super::lint("float_equality").unwrap();
        let format = super::super::lint("format-extra-argument").unwrap();

        set.flag("float_equality", Level::Allow).unwrap();
        set.flag(COMPILER, Level::Deny).unwrap();
        assert_eq!(set.level(float, None), Level::Allow);
        assert_eq!(set.level(format, None), Level::Deny);
        assert!(set.flag("nonsense", Level::Warn).is_err());
    }
}
