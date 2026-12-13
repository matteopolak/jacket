//! The `CodeView` type names native code writes for the debugger (crates/jaic-native/src/
//! codeview_names.rs), on arbitrary text: every Jai type name the compiler can print, and any
//! other text, turns into a name without panicking.
//!
//! What a natvis file matches must stay well formed: every template bracket the conversion adds
//! is closed, in order, so a name whose input has no `<` or `>` has balanced angle brackets.
use jaic_native::codeview_names::codeview_name;

pub fn codeview(data: &[u8]) {
    let name = String::from_utf8_lossy(data);
    let converted = codeview_name(&name);

    if name.contains(['<', '>']) {
        return;
    }

    let mut depth = 0usize;

    for c in converted.chars() {
        match c {
            '<' => depth += 1,
            '>' => {
                depth = depth
                    .checked_sub(1)
                    .unwrap_or_else(|| panic!("`{converted}` closes a bracket it never opened"));
            }
            _ => {}
        }
    }

    assert_eq!(depth, 0, "`{converted}` leaves a template bracket open");
}
