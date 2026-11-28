//! Type names for `CodeView`, which Visual Studio's natvis files match as C++ type names.
//!
//! Jai names such as `[] s64` or `Table(string, s64, null, null, 70, true)` do not parse as
//! C++ names, so a natvis entry cannot name them. In `CodeView` they are written as templates
//! (`jai::Array_View<s64>`, `Table<string,s64,null,null,70,true>`); `editors/debugger/jai.natvis`
//! matches those (docs/tools/debugger-visualizers.md). The built-in types are in a `jai::`
//! namespace, which no Jai name can be in, so they never clash with a struct of the program.

/// `name`, a Jai type name, as the `CodeView` name natvis matches.
///
/// ```text
/// [] s64                 jai::Array_View<s64>
/// [..] *Point            jai::Resizable_Array<Point*>
/// [4] u8                 jai::Fixed_Array<u8,4>
/// Table(string, [] s64)  Table<string,jai::Array_View<s64>>
/// [] Table(s64, s64)::Entry  jai::Array_View<Table<s64,s64>::Entry>
/// (s64) -> bool          jai::Procedure
/// ```
pub(crate) fn codeview_name(name: &str) -> String {
    let name = name.trim();

    if let Some(rest) = name.strip_prefix("[] ") {
        return format!("jai::Array_View<{}>", codeview_name(rest));
    }

    if let Some(rest) = name.strip_prefix("[..] ") {
        return format!("jai::Resizable_Array<{}>", codeview_name(rest));
    }

    if let Some(rest) = name.strip_prefix('[')
        && let Some((count, elem)) = rest.split_once("] ")
        && count.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("jai::Fixed_Array<{},{count}>", codeview_name(elem));
    }

    if let Some(rest) = name.strip_prefix('*') {
        return format!("{}*", codeview_name(rest));
    }

    if name.starts_with('(') || name.starts_with("#type") {
        return "jai::Procedure".to_string();
    }

    if let Some((owner, nested)) = split_scope(name) {
        return format!("{}::{}", codeview_name(owner), codeview_name(nested));
    }

    if let Some(open) = name.find('(')
        && name.ends_with(')')
    {
        let args = split_arguments(&name[open + 1..name.len() - 1]);
        let args: Vec<String> = args.iter().map(|a| codeview_name(a)).collect();

        return format!("{}<{}>", &name[..open], args.join(","));
    }

    name.to_string()
}

/// `Owner::Name` split at its last `::` outside brackets: a struct declared in another's body.
fn split_scope(name: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    let mut last = None;
    let bytes = name.as_bytes();

    for (i, &c) in bytes.iter().enumerate() {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b':' if depth == 0 && bytes.get(i + 1) == Some(&b':') => last = Some(i),
            _ => {}
        }
    }

    last.map(|at| (&name[..at], &name[at + 2..]))
}

/// The comma-separated arguments of a polymorph's name, not splitting inside brackets.
fn split_arguments(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;

    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }

    let last = text[start..].trim();

    if !last.is_empty() {
        parts.push(last);
    }

    parts
}

#[cfg(test)]
mod tests {
    use super::codeview_name;

    #[test]
    fn arrays_become_templates() {
        assert_eq!(codeview_name("[] s64"), "jai::Array_View<s64>");
        assert_eq!(codeview_name("[..] string"), "jai::Resizable_Array<string>");
        assert_eq!(codeview_name("[4] u8"), "jai::Fixed_Array<u8,4>");
        assert_eq!(
            codeview_name("[] [..] *Point"),
            "jai::Array_View<jai::Resizable_Array<Point*>>"
        );
    }

    #[test]
    fn polymorphs_become_templates_with_converted_arguments() {
        assert_eq!(
            codeview_name("Table(string, s64, null, null, 70, true)"),
            "Table<string,s64,null,null,70,true>"
        );
        assert_eq!(
            codeview_name("Pair([] s64, (s64) -> bool)"),
            "Pair<jai::Array_View<s64>,jai::Procedure>"
        );
    }

    #[test]
    fn plain_names_are_unchanged() {
        for name in [
            "string",
            "Any",
            "Type",
            "Type_Info_Struct",
            "s64",
            "Entry",
            "u8",
        ] {
            assert_eq!(codeview_name(name), name);
        }
    }

    #[test]
    fn nested_structs_keep_their_owner() {
        assert_eq!(
            codeview_name("Table(string, s64, null, null, 70, true)::Entry"),
            "Table<string,s64,null,null,70,true>::Entry"
        );
        assert_eq!(
            codeview_name("[] Table(s64, s64)::Entry"),
            "jai::Array_View<Table<s64,s64>::Entry>"
        );
        assert_eq!(codeview_name("*Outer::Inner(4)"), "Outer::Inner<4>*");
        assert_eq!(codeview_name("Pair(A::B, c)"), "Pair<A::B,c>");
    }

    #[test]
    fn procedure_types_have_one_name() {
        assert_eq!(codeview_name("(s64, string) -> bool"), "jai::Procedure");
    }
}
