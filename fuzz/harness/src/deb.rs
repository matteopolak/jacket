//! The Debian package reader of `jacket toolchain add` (crates/jacket/src/deb.rs), on arbitrary
//! bytes: every input is read or refused without panicking.
//!
//! A read package gives a `data.tar` member that lies inside the input, after the `ar` magic and
//! one member header at least, so what is handed to `tar` is never memory the package did not hold.
use jacket_dep::deb::deb_data;

pub fn deb(data: &[u8]) {
    let Ok((name, member)) = deb_data(data) else {
        return;
    };

    assert!(name.starts_with("data.tar"), "the member `{name}` is not the data");

    let start = data.as_ptr() as usize;
    let at = member.as_ptr() as usize;

    assert!(
        at >= start + 68 && at + member.len() <= start + data.len(),
        "the data member lies outside the package"
    );
}
