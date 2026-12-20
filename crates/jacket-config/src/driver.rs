//! How `jaic` words the commands it suggests. Run by `jacket` (`JACKET_DRIVER`), a user types
//! `jacket` commands, so a suggestion names those; run directly, it names `jaic` command lines.
//! Every message that suggests a command goes through [`Driver`], so none spells one itself.
use crate::env::DRIVER;

/// Who started this `jaic`, and so which command lines its suggestions can use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    /// A person at a shell: suggest `jaic` command lines.
    Jaic,
    /// `jacket build`, `run`, `check` and the like: suggest `jacket` commands.
    Jacket,
}

impl Driver {
    /// The driver named by `JACKET_DRIVER`; `Jaic` when it is unset.
    pub fn current() -> Self {
        Self::named(DRIVER.get().as_deref())
    }

    fn named(name: Option<&str>) -> Self {
        match name {
            Some("jacket") => Self::Jacket,
            _ => Self::Jaic,
        }
    }

    /// The command that runs the program on `file` with `args` after `--`.
    ///
    /// ```text
    /// jaic first.jai -interp -- x      jacket run -- x
    /// ```
    pub fn run_with(self, file: &str, args: &str) -> String {
        match self {
            Self::Jaic => format!("jaic {file} -interp -- {args}"),
            Self::Jacket => format!("jacket run -- {args}"),
        }
    }

    /// The command that only checks `file`.
    pub fn check(self, file: &str) -> String {
        match self {
            Self::Jaic => format!("jaic {file} -check"),
            Self::Jacket => "jacket check".into(),
        }
    }

    /// The command that checks without writing output, for a message about `-check`.
    pub fn check_only(self) -> &'static str {
        match self {
            Self::Jaic => "jaic -check",
            Self::Jacket => "jacket check",
        }
    }

    /// The command that builds `main`.
    pub fn build(self, main: &str) -> String {
        match self {
            Self::Jaic => format!("jaic {main}"),
            Self::Jacket => "jacket build".into(),
        }
    }

    /// The command that runs a program in the interpreter, which needs no linker.
    pub fn interpret(self) -> &'static str {
        match self {
            Self::Jaic => "jaic file.jai -interp",
            Self::Jacket => "jacket build -interp",
        }
    }

    /// The command that lists the compiler's options.
    pub fn options(self) -> &'static str {
        match self {
            Self::Jaic => "jaic -help",
            Self::Jacket => "jacket build -help",
        }
    }

    /// The command that passes `args` to the build program, after a lone `-`.
    pub fn build_args(self, file: &str, args: &str) -> String {
        match self {
            Self::Jaic => format!("jaic {file} - {args}"),
            Self::Jacket => format!("jacket build - {args}"),
        }
    }

    /// The general form of a command line.
    pub fn usage(self) -> &'static str {
        match self {
            Self::Jaic => "jaic [options] file.jai [options]",
            Self::Jacket => "jacket build [options] [file.jai] [options]",
        }
    }

    /// What starts the program, for a message that says what runs it.
    pub fn runner(self) -> &'static str {
        match self {
            Self::Jaic => "`-interp`",
            Self::Jacket => "`jacket run`",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jacket_spells_its_own_commands() {
        let jacket = Driver::named(Some("jacket"));

        assert_eq!(jacket.run_with("a.jai", "x"), "jacket run -- x");
        assert_eq!(jacket.check("a.jai"), "jacket check");
        assert_eq!(
            jacket.build_args("a.jai", "release"),
            "jacket build - release"
        );
        assert_eq!(jacket.options(), "jacket build -help");
    }

    #[test]
    fn plain_jaic_spells_jaic_command_lines() {
        for name in [None, Some(""), Some("other")] {
            let jaic = Driver::named(name);

            assert_eq!(jaic.run_with("a.jai", "x"), "jaic a.jai -interp -- x");
            assert_eq!(jaic.check("a.jai"), "jaic a.jai -check");
            assert_eq!(jaic.build_args("a.jai", "release"), "jaic a.jai - release");
            assert_eq!(jaic.options(), "jaic -help");
        }
    }
}
