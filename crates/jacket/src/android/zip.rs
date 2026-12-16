//! Adds uncompressed, aligned entries to a ZIP file. An APK keeps its native libraries stored
//! (not compressed) at offsets the loader can map directly: 16 KiB, the page size of the newest
//! devices, which is also a multiple of the older 4 KiB.
//!
//! Only what an APK from `aapt2` needs is read: one disk, no ZIP64 and the central directory
//! right before the end record.
#![allow(
    clippy::disallowed_methods,
    reason = "a ZIP file is little-endian file data of this tool, not data of a program jaic builds"
)]

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
/// The id `zipalign` gives the padding it writes into a local header's extra field.
const PADDING_ID: u16 = 0xd935;
/// 1980-01-01, so the same input always writes the same bytes.
const DOS_DATE: u16 = 0x0021;

/// A file to store as it is.
pub(crate) struct Stored<'a> {
    /// The path inside the archive (`lib/arm64-v8a/libapp.so`).
    pub name: &'a str,
    pub data: &'a [u8],
    /// The data starts at a multiple of this many bytes from the start of the file.
    pub align: u32,
}

fn le16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The CRC-32 of `data` (IEEE, as ZIP keeps it).
pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;

    for &byte in data {
        crc ^= u32::from(byte);

        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }

    !crc
}

/// `archive` with `files` stored after its entries. Existing entries stay byte for byte where
/// they were.
pub(crate) fn append_stored(archive: &[u8], files: &[Stored]) -> Result<Vec<u8>, String> {
    let bad = |what: &str| format!("the archive is not a ZIP file this tool can extend: {what}");
    let end = archive
        .len()
        .checked_sub(22)
        .and_then(|last| (0..=last).rev().find(|&at| le32(archive, at) == Some(END)))
        .ok_or_else(|| bad("no end record"))?;
    let entries = le16(archive, end + 10).ok_or_else(|| bad("short end record"))?;
    let size = le32(archive, end + 12).ok_or_else(|| bad("short end record"))? as usize;
    let offset = le32(archive, end + 16).ok_or_else(|| bad("short end record"))? as usize;

    if entries == u16::MAX || offset == u32::MAX as usize {
        return Err(bad("ZIP64"));
    }

    let central = archive
        .get(offset..offset + size)
        .ok_or_else(|| bad("the central directory is outside the file"))?;
    let mut out = archive[..offset].to_vec();
    let mut headers = Vec::new();

    for file in files {
        let start = out.len();
        let name = file.name.as_bytes();
        let after_name = start + 30 + name.len();
        let align = file.align.max(1) as usize;
        let mut pad = (align - after_name % align) % align;

        // An extra field is at least a 4-byte header.
        if pad != 0 && pad < 4 {
            pad += align;
        }

        let crc = crc32(file.data);
        let length = u32::try_from(file.data.len()).map_err(|_| bad("a file over 4 GiB"))?;

        out.extend(LOCAL.to_le_bytes());
        out.extend([10, 0, 0, 0, 0, 0, 0, 0]);
        out.extend(DOS_DATE.to_le_bytes());
        out.extend(crc.to_le_bytes());
        out.extend(length.to_le_bytes());
        out.extend(length.to_le_bytes());
        out.extend(
            u16::try_from(name.len())
                .map_err(|_| bad("a long name"))?
                .to_le_bytes(),
        );
        out.extend(
            u16::try_from(pad)
                .map_err(|_| bad("a large alignment"))?
                .to_le_bytes(),
        );
        out.extend(name);

        if pad != 0 {
            out.extend(PADDING_ID.to_le_bytes());
            out.extend(((pad - 4) as u16).to_le_bytes());
            out.resize(out.len() + pad - 4, 0);
        }

        out.extend(file.data);

        headers.extend(CENTRAL.to_le_bytes());
        headers.extend([20, 0, 10, 0, 0, 0, 0, 0, 0, 0]);
        headers.extend(DOS_DATE.to_le_bytes());
        headers.extend(crc.to_le_bytes());
        headers.extend(length.to_le_bytes());
        headers.extend(length.to_le_bytes());
        headers.extend((name.len() as u16).to_le_bytes());
        headers.extend([0; 12]);
        headers.extend(
            u32::try_from(start)
                .map_err(|_| bad("a file over 4 GiB"))?
                .to_le_bytes(),
        );
        headers.extend(name);
    }

    let directory = out.len();

    out.extend(central);
    out.extend(&headers);

    let total = entries
        .checked_add(u16::try_from(files.len()).map_err(|_| bad("too many files"))?)
        .filter(|&total| total != u16::MAX)
        .ok_or_else(|| bad("too many entries"))?;

    out.extend(END.to_le_bytes());
    out.extend([0; 4]);
    out.extend(total.to_le_bytes());
    out.extend(total.to_le_bytes());
    out.extend(((central.len() + headers.len()) as u32).to_le_bytes());
    out.extend((directory as u32).to_le_bytes());
    out.extend([0, 0]);
    Ok(out)
}

/// An entry of an archive as it is kept in the file: its data is stored or compressed as it
/// was, so moving it to another archive or under another name does not touch the bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub name: String,
    /// 0 for stored, 8 for deflated.
    pub method: u16,
    pub crc: u32,
    /// The length of the data once it is unpacked.
    pub size: u32,
    /// The data as the archive keeps it.
    pub data: Vec<u8>,
}

impl Entry {
    /// A stored entry holding `data`.
    pub(super) fn stored(name: impl Into<String>, data: &[u8]) -> Result<Entry, String> {
        Ok(Entry {
            name: name.into(),
            method: 0,
            crc: crc32(data),
            size: u32::try_from(data.len()).map_err(|_| "a file over 4 GiB".to_string())?,
            data: data.to_vec(),
        })
    }
}

/// Every file of `archive` (folders are left out), in the order of its central directory.
pub(crate) fn entries(archive: &[u8]) -> Result<Vec<Entry>, String> {
    let bad = |what: &str| format!("the archive is not a ZIP file this tool can read: {what}");
    let end = archive
        .len()
        .checked_sub(22)
        .and_then(|last| (0..=last).rev().find(|&at| le32(archive, at) == Some(END)))
        .ok_or_else(|| bad("no end record"))?;
    let count = le16(archive, end + 10).ok_or_else(|| bad("short end record"))?;
    let mut at = le32(archive, end + 16).ok_or_else(|| bad("short end record"))? as usize;
    let mut found = Vec::new();

    for _ in 0..count {
        let field16 = |offset: usize| le16(archive, at + offset).ok_or_else(|| bad("short entry"));
        let field32 = |offset: usize| le32(archive, at + offset).ok_or_else(|| bad("short entry"));

        if field32(0)? != CENTRAL {
            return Err(bad("a bad central directory entry"));
        }

        let method = field16(10)?;
        let crc = field32(16)?;
        let packed = field32(20)? as usize;
        let size = field32(24)?;
        let name_len = field16(28)? as usize;
        let extra_len = field16(30)? as usize;
        let comment_len = field16(32)? as usize;
        let local = field32(42)? as usize;
        let name = archive
            .get(at + 46..at + 46 + name_len)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .ok_or_else(|| bad("a name that is not text"))?
            .to_string();

        if le32(archive, local) != Some(LOCAL) {
            return Err(bad("a bad local header"));
        }

        let start = local
            + 30
            + le16(archive, local + 26).ok_or_else(|| bad("short entry"))? as usize
            + le16(archive, local + 28).ok_or_else(|| bad("short entry"))? as usize;
        let data = archive
            .get(start..start + packed)
            .ok_or_else(|| bad("data outside the file"))?
            .to_vec();

        if !name.ends_with('/') {
            found.push(Entry {
                name,
                method,
                crc,
                size,
                data,
            });
        }

        at += 46 + name_len + extra_len + comment_len;
    }

    Ok(found)
}

/// A new archive holding `files`, each as the entry keeps its data.
pub(crate) fn write(files: &[Entry]) -> Result<Vec<u8>, String> {
    let bad = |what: &str| format!("cannot write a ZIP file: {what}");
    let mut out = Vec::new();
    let mut headers = Vec::new();

    for file in files {
        let name = file.name.as_bytes();
        let name_len = u16::try_from(name.len()).map_err(|_| bad("a long name"))?;
        let packed = u32::try_from(file.data.len()).map_err(|_| bad("a file over 4 GiB"))?;
        let version: u16 = if file.method == 0 {
            10
        } else {
            20
        };
        let start = u32::try_from(out.len()).map_err(|_| bad("a file over 4 GiB"))?;

        out.extend(LOCAL.to_le_bytes());
        out.extend(version.to_le_bytes());
        out.extend([0, 0]);
        out.extend(file.method.to_le_bytes());
        out.extend([0, 0]);
        out.extend(DOS_DATE.to_le_bytes());
        out.extend(file.crc.to_le_bytes());
        out.extend(packed.to_le_bytes());
        out.extend(file.size.to_le_bytes());
        out.extend(name_len.to_le_bytes());
        out.extend([0, 0]);
        out.extend(name);
        out.extend(&file.data);

        headers.extend(CENTRAL.to_le_bytes());
        headers.extend(version.to_le_bytes());
        headers.extend(version.to_le_bytes());
        headers.extend([0, 0]);
        headers.extend(file.method.to_le_bytes());
        headers.extend([0, 0]);
        headers.extend(DOS_DATE.to_le_bytes());
        headers.extend(file.crc.to_le_bytes());
        headers.extend(packed.to_le_bytes());
        headers.extend(file.size.to_le_bytes());
        headers.extend(name_len.to_le_bytes());
        headers.extend([0; 12]);
        headers.extend(start.to_le_bytes());
        headers.extend(name);
    }

    let directory = u32::try_from(out.len()).map_err(|_| bad("a file over 4 GiB"))?;
    let count = u16::try_from(files.len())
        .ok()
        .filter(|&count| count != u16::MAX)
        .ok_or_else(|| bad("too many files"))?;

    out.extend(&headers);
    out.extend(END.to_le_bytes());
    out.extend([0, 0, 0, 0]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(
        u32::try_from(headers.len())
            .map_err(|_| bad("a large directory"))?
            .to_le_bytes(),
    );
    out.extend(directory.to_le_bytes());
    out.extend([0, 0]);
    Ok(out)
}

/// The entries of `archive`: name, where its data starts, and the data (stored entries only).
#[cfg(test)]
pub(crate) fn read_stored(archive: &[u8]) -> Vec<(String, usize, Vec<u8>)> {
    let end = (0..archive.len() - 21)
        .rev()
        .find(|&at| le32(archive, at) == Some(END))
        .unwrap();
    let count = le16(archive, end + 10).unwrap();
    let mut at = le32(archive, end + 16).unwrap() as usize;
    let mut found = Vec::new();

    for _ in 0..count {
        assert_eq!(le32(archive, at), Some(CENTRAL));

        let method = le16(archive, at + 10).unwrap();
        let crc = le32(archive, at + 16).unwrap();
        let size = le32(archive, at + 24).unwrap() as usize;
        let name_len = le16(archive, at + 28).unwrap() as usize;
        let extra_len = le16(archive, at + 30).unwrap() as usize;
        let comment_len = le16(archive, at + 32).unwrap() as usize;
        let local = le32(archive, at + 42).unwrap() as usize;
        let name = String::from_utf8(archive[at + 46..at + 46 + name_len].to_vec()).unwrap();

        assert_eq!(le32(archive, local), Some(LOCAL));

        let data = local
            + 30
            + le16(archive, local + 26).unwrap() as usize
            + le16(archive, local + 28).unwrap() as usize;
        let bytes = archive[data..data + size].to_vec();

        if method == 0 {
            assert_eq!(crc32(&bytes), crc, "{name}");
        }

        found.push((name, data, bytes));
        at += 46 + name_len + extra_len + comment_len;
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: [u8; 22] = [
        0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];

    #[test]
    fn the_crc_is_the_standard_one() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn files_are_stored_at_the_alignment_asked_for() {
        let first = vec![7u8; 100];
        let second = b"second".to_vec();
        let archive = append_stored(
            &EMPTY,
            &[
                Stored {
                    name: "lib/arm64-v8a/libapp.so",
                    data: &first,
                    align: 16384,
                },
                Stored {
                    name: "lib/x86_64/libapp.so",
                    data: &second,
                    align: 16384,
                },
            ],
        )
        .unwrap();
        let entries = read_stored(&archive);

        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, "lib/arm64-v8a/libapp.so");
        assert_eq!(entries[0].1 % 16384, 0);
        assert_eq!(entries[0].2, first);
        assert_eq!(entries[1].1 % 16384, 0);
        assert_eq!(entries[1].2, second);
    }

    #[test]
    fn what_was_there_stays_where_it_was() {
        let once = append_stored(
            &EMPTY,
            &[Stored {
                name: "a",
                data: b"one",
                align: 4,
            }],
        )
        .unwrap();
        let twice = append_stored(
            &once,
            &[Stored {
                name: "b",
                data: b"two",
                align: 4,
            }],
        )
        .unwrap();
        let entries = read_stored(&twice);

        assert_eq!(
            entries.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(entries[0].2, b"one");
        assert_eq!(entries[1].2, b"two");
        assert_eq!(entries[1].1 % 4, 0);
    }

    #[test]
    fn entries_keep_their_bytes_when_they_are_written_under_other_names() {
        let source = append_stored(
            &EMPTY,
            &[Stored {
                name: "AndroidManifest.xml",
                data: b"<manifest/>",
                align: 4,
            }],
        )
        .unwrap();
        let mut moved = entries(&source).unwrap();

        assert_eq!(moved[0].name, "AndroidManifest.xml");
        moved[0].name = "base/manifest/AndroidManifest.xml".into();
        moved.push(Entry::stored("BundleConfig.pb", b"").unwrap());

        let written = write(&moved).unwrap();
        let back = entries(&written).unwrap();

        assert_eq!(back, moved);
        assert_eq!(read_stored(&written)[0].2, b"<manifest/>");
    }

    #[test]
    fn anything_but_a_zip_is_refused() {
        assert!(entries(b"not a zip file at all, really").is_err());
        assert!(append_stored(b"not a zip file at all, really", &[]).is_err());
    }
}
