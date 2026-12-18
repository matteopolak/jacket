//! The binary forms the compiler keeps on disk between runs (`jaic-codec`, `unit_cache::codec`
//! and the segment files of `unit_cache::disk`), read from arbitrary bytes. The first byte picks
//! the form. Reading must never panic, and what was read must write again as it read: writing it,
//! reading that and writing it once more gives the same bytes. A segment file in the folder of a
//! store must be read, or skipped, whatever it holds.
use jaic::ir::Func;
use jaic::sema::unit_cache::disk::{DiskStore, Kind};
use jaic::sema::unit_cache::{StoredBody, StoredModify, StoredValue, codec};
use jaic_codec::{Decode, Encode, from_bytes, to_bytes};

fn again<T: Encode + Decode>(bytes: &[u8]) {
    let Some(value) = from_bytes::<T>(bytes) else {
        return;
    };
    let written = to_bytes(&value);
    let Some(back) = from_bytes::<T>(&written) else {
        panic!("what was read does not read again from what it was written as");
    };

    assert_eq!(to_bytes(&back), written, "writing it again gives other bytes");
}

pub fn codec(data: &[u8]) {
    let Some((&form, rest)) = data.split_first() else {
        return;
    };

    match form % 7 {
        0 => again::<Func>(rest),
        1 => again::<StoredBody>(rest),
        2 => again::<Vec<StoredValue>>(rest),
        3 => again::<StoredModify>(rest),
        4 => {
            if let Some(records) = codec::decode(rest) {
                let written = codec::encode(&records);

                assert!(
                    codec::decode(&written).is_some(),
                    "unit records do not read again from what they were written as"
                );
            }
        }
        5 => jaic_cranelift::check_unwind_bytes(rest),
        _ => {
            let dir = std::env::temp_dir().join(format!("jai-fuzz-codec-{}", std::process::id()));
            let segment = dir.join("0000000000000000000000000000000000000000-seg.jcs");
            let store = dir.join("cache");
            let folder = store.join(format!("{:016x}-fuzz", 1)).join(format!("{:016x}", 1));

            std::fs::create_dir_all(&folder).expect("the folder is made");
            std::fs::write(folder.join(segment.file_name().expect("a name")), rest)
                .expect("the segment is written");

            if let Some(store) = DiskStore::open(&store, 1, "fuzz", 1, 1 << 20) {
                let _ = store.get(Kind::Body, "a");
                let _ = store.get(Kind::Unit, "");
                let _ = store.len();
            }

            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
