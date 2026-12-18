//! Which build of a program a file is, without reading all of it.

use std::fmt::Write;
use std::path::Path;

/// A name for the executable at `path` that changes when it is built again: its build id (the GNU
/// build id of an ELF file, the UUID of a Mach-O one), which is read from the start of the file
/// and is the same for a build that produces the same bytes. A file without one (a Windows
/// executable) is named by its contents.
///
/// An error is a file that cannot be opened or examined.
pub(crate) fn of(path: &Path) -> std::io::Result<String> {
    let file = std::fs::File::open(path)?;
    let meta = file.metadata()?;

    if let Some(id) = build_id(file) {
        let mut name = String::from("build-id:");

        for byte in id {
            let _ = write!(name, "{byte:02x}");
        }

        return Ok(name);
    }

    // No build id (a Windows executable): the bytes name the build, as a size and time may
    // not change with a rebuild.
    let stamp = jaic::sema::unit_cache::disk::content_stamp(path).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "the file cannot be read")
    })?;

    Ok(format!("content:{}:{stamp:016x}", meta.len()))
}

fn build_id(file: std::fs::File) -> Option<Vec<u8>> {
    use object::Object;

    // Reads only the parts of the file the parser asks for.
    let cache = object::read::ReadCache::new(file);
    let parsed = object::read::File::parse(&cache).ok()?;

    if let Ok(Some(id)) = parsed.build_id() {
        return Some(id.to_vec());
    }

    parsed.mach_uuid().ok().flatten().map(|uuid| uuid.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_built_program_is_named_by_its_build_id_where_there_is_one() {
        let name = of(&std::env::current_exe().unwrap()).unwrap();

        if cfg!(any(target_os = "linux", target_os = "macos")) {
            assert!(name.starts_with("build-id:"), "{name}");
        }

        assert_eq!(name, of(&std::env::current_exe().unwrap()).unwrap());
    }

    #[test]
    fn a_file_without_a_build_id_is_named_by_what_is_in_it() {
        let dir = test_support::TempDir::new("identity");
        let file = dir.join("tool");

        std::fs::write(&file, "one").unwrap();
        let first = of(&file).unwrap();

        assert!(first.starts_with("content:3:"), "{first}");
        assert_eq!(first, of(&file).unwrap());

        // The same bytes at a later time are the same build; other bytes of the same length and
        // time are another.
        let time = std::fs::metadata(&file).unwrap().modified().unwrap();

        std::fs::write(&file, "two").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert_ne!(first, of(&file).unwrap());

        std::fs::write(&file, "three").unwrap();
        assert!(of(&file).unwrap().starts_with("content:5:"));
        assert!(of(&dir.join("missing")).is_err());
    }
}
