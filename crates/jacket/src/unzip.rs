//! Unpacks `.zip` archives, which the `tar` of most Linux systems does not read.
use std::path::{Component, Path};

/// The signature of an archive's first member, and of one that is empty.
const SIGNATURES: [&[u8]; 2] = [b"PK\x03\x04", b"PK\x05\x06"];
/// The record that ends an archive, and what starts the entry of a member in its directory.
const END: &[u8] = b"PK\x05\x06";
const ENTRY: &[u8] = b"PK\x01\x02";

/// Whether `bytes` start as a `.zip` does.
#[must_use]
pub(crate) fn is_zip(bytes: &[u8]) -> bool {
    SIGNATURES.iter().any(|start| bytes.starts_with(start))
}

/// Writes the files of the archive `bytes` below the existing folder `dest`. A name that leaves
/// the folder is an error, and so is a member that is encrypted, larger than 4 GB, or compressed
/// with anything but deflate.
///
/// ```ignore
/// unzip(&std::fs::read("release.zip")?, Path::new("release"))?;
/// ```
pub(crate) fn unzip(bytes: &[u8], dest: &Path) -> Result<(), String> {
    let end = bytes
        .windows(END.len())
        .rposition(|window| window == END)
        .ok_or("it is not a zip archive")?;
    let members = short(bytes, end + 10)?;
    let mut at = long(bytes, end + 16)?;

    for _ in 0..members {
        if bytes.get(at..at + 4) != Some(ENTRY) {
            return Err("its directory is damaged".into());
        }

        let (name_length, extra, comment) = (
            short(bytes, at + 28)?,
            short(bytes, at + 30)?,
            short(bytes, at + 32)?,
        );
        let name = range(bytes, at + 46, name_length)?;
        let name = std::str::from_utf8(name).map_err(|_| "a name in it is not UTF-8")?;
        let member = Member {
            flags: short(bytes, at + 8)?,
            method: short(bytes, at + 10)?,
            packed: long(bytes, at + 20)?,
            size: long(bytes, at + 24)?,
            offset: long(bytes, at + 42)?,
        };

        at += 46 + name_length + extra + comment;
        let relative = Path::new(name);

        if name.contains('\\')
            || !relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(format!("`{name}` in it is not a path below a folder"));
        }

        let path = dest.join(relative);
        let failed = |e: std::io::Error| format!("{}: {e}", path.display());

        if name.ends_with('/') {
            std::fs::create_dir_all(&path).map_err(failed)?;
            continue;
        }

        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }

        let contents = member
            .contents(bytes)
            .map_err(|e| format!("`{name}` in it {e}"))?;

        std::fs::write(&path, contents).map_err(failed)?;
    }

    Ok(())
}

/// What the directory says of one member.
struct Member {
    flags: usize,
    method: usize,
    packed: usize,
    size: usize,
    offset: usize,
}

impl Member {
    fn contents(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        if self.flags & 1 != 0 {
            return Err("is encrypted".into());
        }

        // The fields of a larger one are all ones, and the numbers are elsewhere.
        if [self.packed, self.size, self.offset].contains(&(u32::MAX as usize)) {
            return Err("is larger than 4 GB".into());
        }

        // The header before the data repeats the name, with extra fields of its own.
        let start =
            self.offset + 30 + short(bytes, self.offset + 26)? + short(bytes, self.offset + 28)?;
        let packed = range(bytes, start, self.packed)?;
        let contents = match self.method {
            0 => packed.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(packed, self.size)
                .map_err(|e| format!("is damaged: {e}"))?,
            other => return Err(format!("is compressed with method {other}, not deflate")),
        };

        if contents.len() != self.size {
            return Err("is damaged: it has another size than its entry says".into());
        }

        Ok(contents)
    }
}

fn range(bytes: &[u8], at: usize, length: usize) -> Result<&[u8], String> {
    at.checked_add(length)
        .and_then(|end| bytes.get(at..end))
        .ok_or_else(|| "it is cut short".into())
}

fn short(bytes: &[u8], at: usize) -> Result<usize, String> {
    let two = range(bytes, at, 2)?;

    Ok(usize::from(two[0]) | usize::from(two[1]) << 8)
}

fn long(bytes: &[u8], at: usize) -> Result<usize, String> {
    Ok(short(bytes, at)? | short(bytes, at + 2)? << 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An archive of `files`, deflated, as (name, contents).
    #[allow(clippy::disallowed_methods)] // The format's numbers are little-endian everywhere.
    fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
        let two = |n: usize| u16::try_from(n).unwrap().to_le_bytes();
        let four = |n: usize| u32::try_from(n).unwrap().to_le_bytes();
        let mut out = Vec::new();
        let mut directory = Vec::new();

        for (name, contents) in files {
            let packed = miniz_oxide::deflate::compress_to_vec(contents, 6);
            let offset = out.len();
            // Version, flags, method, time, date, checksum (which the reader leaves to the
            // archive's own hash), sizes, lengths.
            let mut fields = Vec::new();

            fields.extend(two(20));
            fields.extend(two(0));
            fields.extend(two(8));
            fields.extend(four(0));
            fields.extend(four(0));
            fields.extend(four(packed.len()));
            fields.extend(four(contents.len()));
            fields.extend(two(name.len()));
            fields.extend(two(0));

            out.extend(b"PK\x03\x04");
            out.extend(&fields);
            out.extend(name.as_bytes());
            out.extend(packed);

            directory.extend(ENTRY);
            directory.extend(two(20));
            directory.extend(&fields);
            directory.extend([0; 10]);
            directory.extend(four(offset));
            directory.extend(name.as_bytes());
        }

        let start = out.len();

        out.extend(&directory);
        out.extend(END);
        out.extend([0; 4]);
        out.extend(two(files.len()));
        out.extend(two(files.len()));
        out.extend(four(directory.len()));
        out.extend(four(start));
        out.extend([0; 2]);

        out
    }

    #[test]
    fn an_archive_is_unpacked_with_its_folders() {
        let dir = test_support::TempDir::new("unzip");
        let long = b"abcabcabc".repeat(1000);
        let archive = zipped(&[("include/a.h", b"int a;\n"), ("lib/b", &long)]);

        assert!(is_zip(&archive));
        unzip(&archive, dir.path()).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("include/a.h")).unwrap(),
            b"int a;\n"
        );
        assert_eq!(std::fs::read(dir.path().join("lib/b")).unwrap(), long);
    }

    #[test]
    fn a_name_outside_the_folder_is_an_error() {
        let dir = test_support::TempDir::new("unzip-outside");

        for name in ["../a", "/a", "b/../../a", "..\\a"] {
            let error = unzip(&zipped(&[(name, b"x")]), dir.path()).unwrap_err();

            assert!(error.contains("not a path below a folder"), "{error}");
        }
    }

    #[test]
    fn a_damaged_archive_is_an_error() {
        let dir = test_support::TempDir::new("unzip-damaged");
        let archive = zipped(&[("a", b"contents")]);
        let mut cut = archive[..4].to_vec();

        cut.extend(&archive[20..]);
        assert!(unzip(&cut, dir.path()).is_err());
        assert!(unzip(b"PK\x03\x04", dir.path()).is_err());
    }
}
