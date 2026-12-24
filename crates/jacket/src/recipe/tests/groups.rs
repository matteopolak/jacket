//! The parts of a recipe that divide its declarations: groups and procedure tables.

use super::{SMALL, parse};

#[test]
fn a_mistake_in_a_group_is_an_error_naming_it() {
    let with = |lines: &str| parse(&SMALL.replace("[build]", &format!("{lines}\n[build]")));
    let good = "[[bindings.groups]]\nname = \"calls\"\nwithout = \"No_Calls\"\nfunctions = true\n";

    with(good).unwrap();

    for (lines, says) in [
        (good.replace("\"calls\"", "\"module\""), "`module` in"),
        (good.replace("\"calls\"", "\"../up\""), "`../up` in"),
        (good.replace("\"No_Calls\"", "\"../Up\""), "needs `without`"),
        (
            good.replace("without = \"No_Calls\"\n", ""),
            "needs `without`",
        ),
        (
            good.replace("functions = true\n", ""),
            "`calls` selects nothing",
        ),
        (
            format!("{good}{}", good.replace("\"calls\"", "\"more\"")),
            "`calls` and `more` share",
        ),
        (
            format!("exported = \"A :: 1;\"\n{good}"),
            "`exported` does not work",
        ),
    ] {
        let error = with(&lines).unwrap_err();

        assert!(error.contains(says), "{lines}: {error}");
    }
}

#[test]
fn a_mistake_in_a_procedure_table_is_an_error_naming_it() {
    let with = |lines: &str| parse(&SMALL.replace("[build]", &format!("{lines}\n[build]")));
    let good = "[[bindings.procedure-tables]]\nname = \"Core\"\nsections = [\"SM_VERSION_*\"]\n";

    with(good).unwrap();

    for (lines, says) in [
        (good.replace("\"Core\"", "\"core\""), "`core` in"),
        (good.replace("\"Core\"", "\"A.B\""), "`A.B` in"),
        (good.replace("name = \"Core\"\n", ""), "`` in"),
        (good.replace("sections", "section"), "section"),
        (
            format!("{good}{good}"),
            "two procedure tables are named `Core`",
        ),
        (
            format!("cplusplus = true\n{good}"),
            "`cplusplus` does not work",
        ),
        (
            format!("wrapper-prefix = \"SMW_\"\n{good}"),
            "`wrapper-prefix` does not work",
        ),
        (
            format!(
                "{good}[[bindings.groups]]\nname = \"calls\"\nwithout = \"No_Calls\"\nfunctions = true\n"
            ),
            "`groups` does not work",
        ),
    ] {
        let error = with(&lines).unwrap_err();

        assert!(error.contains(says), "{lines}: {error}");
    }
}
