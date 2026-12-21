//! lld for the link of an unoptimized build on Linux.
//!
//! An unoptimized build is mostly the front end and code generation, and the link of the result is
//! a tenth to a third of what is left: lld needs about half the instructions the system linker
//! does. The system `cc` stays the driver, so libraries, startup files and the C library come
//! from it as before; it is only told which linker to start.
use std::ffi::OsString;
use std::path::Path;

use jaic_toolchain::{Found, Lookup, Origin, Os};

/// What to give the driver `found` so that lld links an unoptimized build, when that is wanted and
/// possible: the build is `unoptimized`, for the Linux host itself (`host_link`, with no sanitizer),
/// by the system's `cc`, and nothing named a linker (`chosen` holds the link's own driver
/// arguments, and `JAIC_LINKER` or `-linker` would have made `found` an override). The arguments
/// are `-fuse-ld=lld`, and `-B` for the folder of `ld.lld` when it is not on `PATH`.
///
/// Without lld nothing is added: the system linker is the default, and an installed lld only
/// makes the link faster.
///
/// ```ignore
/// // `ld.lld` is in `/usr/bin`, as `cc` is.
/// let cc = Found::new("/usr/bin/cc", Origin::System);
///
/// assert_eq!(lld_arguments(&lookup, &cc, true, &[]), ["-fuse-ld=lld"]);
/// assert!(lld_arguments(&lookup, &cc, false, &[]).is_empty());
/// ```
pub(crate) fn lld_arguments(
    lookup: &Lookup,
    found: &Found,
    unoptimized_host_link: bool,
    chosen: &[OsString],
) -> Vec<OsString> {
    if !unoptimized_host_link
        || lookup.host.os() != Os::Linux
        || found.origin != Origin::System
        || found.program.file_name().is_none_or(|name| name != "cc")
        || chosen.iter().any(names_a_linker)
    {
        return Vec::new();
    }

    let Some(lld) = lookup.llvm_tool("ld.lld") else {
        return Vec::new();
    };
    let mut args = vec![OsString::from("-fuse-ld=lld")];

    // The driver finds `ld.lld` on `PATH`; elsewhere it is told where to look.
    if lookup.which("ld.lld").as_deref() != Some(lld.as_path())
        && let Some(dir) = lld.parent().map(Path::as_os_str)
    {
        let mut flag = OsString::from("-B");

        flag.push(dir);
        args.push(flag);
    }

    args
}

/// Whether a driver argument chooses the linker: `-fuse-ld=`, `--ld-path=` or `-B`.
fn names_a_linker(arg: &OsString) -> bool {
    let arg = arg.to_string_lossy();

    arg.starts_with("-fuse-ld=") || arg.starts_with("--ld-path=") || arg.starts_with("-B")
}

#[cfg(test)]
mod tests {
    use jaic_toolchain::testing::FakeHost;

    use super::*;

    fn args(host: &FakeHost, unoptimized: bool, chosen: &[&str]) -> Vec<String> {
        let lookup = Lookup::new(host).with_llvm_bins(|| vec!["/llvm/bin".into()]);
        let cc = Found::new("/usr/bin/cc", Origin::System);
        let chosen: Vec<OsString> = chosen.iter().map(OsString::from).collect();

        lld_arguments(&lookup, &cc, unoptimized, &chosen)
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn debian_with_lld() -> FakeHost {
        let mut host = FakeHost::debian();

        host.file("/usr/bin/ld.lld");
        host
    }

    #[test]
    fn an_unoptimized_link_uses_lld_when_it_is_found() {
        assert_eq!(args(&debian_with_lld(), true, &[]), ["-fuse-ld=lld"]);
    }

    #[test]
    fn the_system_linker_links_when_there_is_no_lld() {
        assert!(args(&FakeHost::debian(), true, &[]).is_empty());
    }

    #[test]
    fn an_optimized_link_keeps_the_system_linker() {
        assert!(args(&debian_with_lld(), false, &[]).is_empty());
    }

    #[test]
    fn a_linker_the_program_asked_for_is_kept() {
        for chosen in ["-fuse-ld=mold", "--ld-path=/opt/ld", "-B/opt"] {
            assert!(
                args(&debian_with_lld(), true, &[chosen]).is_empty(),
                "{chosen}"
            );
        }
    }

    #[test]
    fn an_lld_off_the_path_is_found_by_the_driver_through_its_folder() {
        let mut host = FakeHost::debian();

        host.file("/llvm/bin/ld.lld");
        assert_eq!(args(&host, true, &[]), ["-fuse-ld=lld", "-B/llvm/bin"]);
    }

    #[test]
    fn a_mac_and_an_overridden_linker_are_left_alone() {
        let mut mac = FakeHost::mac();

        mac.file("/opt/homebrew/bin/ld.lld");
        assert!(args(&mac, true, &[]).is_empty());

        let host = debian_with_lld();
        let lookup = Lookup::new(&host);
        let named = Found::new("/usr/bin/cc", Origin::Override("JAIC_LINKER"));

        assert!(lld_arguments(&lookup, &named, true, &[]).is_empty());
    }
}
