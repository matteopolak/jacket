//! Strings that are not code, through the session.

use test_support::lsp::{open, position, uri};

use crate::interpolates::{SOURCE, hole};

#[test]
fn quoted_sql_is_not_code() {
    let s = open(SOURCE);

    assert!(s.in_interpolation_hole(&uri(), hole(0, 3)));
    let line = SOURCE.lines().nth(6).unwrap();
    let base = SOURCE.find(line).unwrap();
    let quoted = line.find("'%user_id'").unwrap() + 4;

    assert!(!s.in_interpolation_hole(&uri(), position(SOURCE, base + quoted)));
    assert!(
        s.hover(&uri(), position(SOURCE, base + quoted))
            .unwrap()
            .is_none()
    );
}
