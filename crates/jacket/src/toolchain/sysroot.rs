//! `jacket toolchain add <linux target>`: a sysroot of pinned Debian packages, for linking a
//! Linux program on a machine whose own C library is not the target's.
use std::path::{Path, PathBuf};

use jaic::target::Target;
use jaic_toolchain::{Host, cache, pins};

use crate::staging::{self, Staging};

/// A package's absolute links mean paths in the system it installs into, which here is the
/// sysroot: left as they are, `libm.so -> /lib/...` would name the host's files.
#[cfg(unix)]
mod links {
    use std::path::{Path, PathBuf};

    /// Rewrites every absolute link under `sysroot` as a relative one to the same place in it.
    pub(super) fn keep_inside(sysroot: &Path) -> Result<(), String> {
        walk(sysroot, Path::new("")).map_err(|e| format!("{}: {e}", sysroot.display()))
    }

    fn walk(sysroot: &Path, folder: &Path) -> std::io::Result<()> {
        for entry in std::fs::read_dir(sysroot.join(folder))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();

            if kind.is_dir() {
                walk(sysroot, &folder.join(entry.file_name()))?;
            } else if kind.is_symlink() {
                let target = std::fs::read_link(&path)?;

                if let Ok(inside) = target.strip_prefix("/") {
                    let up: PathBuf = folder.components().map(|_| "..").collect();

                    std::fs::remove_file(&path)?;
                    std::os::unix::fs::symlink(up.join(inside), &path)?;
                }
            }
        }

        Ok(())
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn an_absolute_link_points_inside_the_sysroot() {
            let dir = test_support::TempDir::new("sysroot-links");
            let lib = dir.join("usr/lib");

            std::fs::create_dir_all(&lib).unwrap();
            dir.write("lib/arch/libm.so.6", "library");
            std::os::unix::fs::symlink("/lib/arch/libm.so.6", lib.join("libm.so")).unwrap();
            super::keep_inside(dir.path()).unwrap();

            assert_eq!(
                std::fs::read_link(lib.join("libm.so")).unwrap(),
                std::path::Path::new("../../lib/arch/libm.so.6")
            );
            assert_eq!(
                std::fs::read_to_string(lib.join("libm.so")).unwrap(),
                "library"
            );
        }
    }
}

/// Windows' `tar` makes no links that could leave the folder.
#[cfg(not(unix))]
mod links {
    pub(super) fn keep_inside(_sysroot: &std::path::Path) -> Result<(), String> {
        Ok(())
    }
}

/// Downloads the target's packages (each checked against its pinned sha256), unpacks them into
/// `<cache>/<triple>/sysroot` and returns that folder. `say` is told about each package.
///
/// The folder appears only when every package unpacked: the work is done in a sibling that is
/// renamed at the end, so an interrupted run leaves no half sysroot for a build to find, and two
/// runs at once each work in their own.
pub(super) fn add(target: Target, host: &dyn Host, say: &dyn Fn(&str)) -> Result<PathBuf, String> {
    let pin = pins::sysroot(target)
        .ok_or_else(|| format!("there is no sysroot to fetch for {target}"))?;
    let entry = cache::entry_dir(host, target).ok_or("no cache folder: HOME is not set")?;
    let packages = pins::debian_packages(pin.debian_arch);
    let downloads = cache::root(host)
        .ok_or("no cache folder: HOME is not set")?
        .join("downloads");

    put(&entry, |work| unpack_all(&packages, &downloads, work, say))
}

/// Makes `<entry>/sysroot` of what `fill` puts in the folder it is given.
fn put(entry: &Path, fill: impl FnOnce(&Path) -> Result<(), String>) -> Result<PathBuf, String> {
    let work = Staging::new(entry, "sysroot")?;

    fill(work.path())?;
    let sysroot = entry.join("sysroot");

    staging::replace(work.path(), &sysroot)?;
    Ok(sysroot)
}

fn unpack_all(
    packages: &pins::DebianPins,
    downloads: &Path,
    work: &Path,
    say: &dyn Fn(&str),
) -> Result<(), String> {
    for (index, pin) in packages.packages.iter().enumerate() {
        say(&format!(
            "{} {} ({}/{})",
            pin.package,
            pin.version,
            index + 1,
            packages.packages.len()
        ));
        let deb = downloads.join(format!("{}.deb", pin.sha256));

        super::fetch::pinned(
            &format!("{}/{}", packages.mirror, pin.path),
            pin.sha256,
            &deb,
        )?;
        super::fetch::unpack_deb(&deb, &work.join(".unpack"), work)?;
    }

    let _ = std::fs::remove_dir_all(work.join(".unpack"));

    links::keep_inside(work)?;

    if !work.join("usr").is_dir() {
        return Err("the packages unpacked no `usr` folder".into());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::put;

    /// Two `jacket toolchain add` of one target: the second starts and ends while the first is
    /// still unpacking.
    #[test]
    fn a_second_add_leaves_the_first_ones_files_alone() {
        let dir = test_support::TempDir::new("sysroot-two-adds");
        let entry = dir.join("entry");
        let write = |work: &std::path::Path, name: &str| {
            std::fs::write(work.join(name), name).map_err(|e| e.to_string())
        };

        let sysroot = put(&entry, |first| {
            write(first, "a")?;
            put(&entry, |second| {
                write(second, "a")?;
                write(second, "b")
            })?;
            write(first, "b")
        })
        .unwrap();

        assert!(sysroot.join("a").is_file());
        assert!(sysroot.join("b").is_file());
    }
}
