//! Every standard-library module that exports writes the records again after it is imported:
//! compile the unit, export it, declare it in a fresh `Compiler` from the records, and export
//! that. Equal records mean importing lost nothing a user could see
//! ([module cache](../../../docs/compiler/module-cache.md#step-a-writing-and-loading-a-unit)).
//!
//! Ours: Jacket's own tooling and the compiler/library contract
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::sema::unit_cache::{codec, export_unit, reexport_unit};
use jaic::sema::{NativeFs, Options};

fn stdlib() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stdlib")
}

fn options() -> Options {
    let mut options = Options::host();

    options.set_stdlib(&NativeFs, &stdlib());
    options.import_paths = vec![stdlib()];
    options
}

/// The entry files of the standard library's modules, in name order.
fn modules() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(stdlib())
        .unwrap()
        .filter_map(|e| {
            let entry = e.ok()?.path().join("module.jai");

            entry.is_file().then_some(entry)
        })
        .collect();

    out.sort();
    out
}

#[test]
fn an_imported_standard_library_unit_exports_the_records_it_was_made_from() {
    let mut exported = 0;
    let mut wrong = Vec::new();

    for entry in modules() {
        let fs = Arc::new(NativeFs);
        let records = match export_unit(options(), fs.clone(), &entry) {
            Ok(records) => records,
            // A unit the writer cannot write yet is compiled from source.
            Err(error) => {
                eprintln!("skip {}: {error:?}", entry.display());
                continue;
            }
        };

        exported += 1;

        // The bytes of the records read back as the same records.
        let bytes = codec::encode(&records);

        if codec::decode(&bytes).as_ref() != Some(&records) {
            wrong.push(format!("{}: the bytes do not read back", entry.display()));
        }


        match reexport_unit(options(), fs, &entry, &records) {
            Ok(again) if again == records => {}
            Ok(again) => {
                let at = records
                    .entities
                    .iter()
                    .zip(&again.entities)
                    .position(|(a, b)| a != b);

                if let Some(i) = at {
                    eprintln!("{:?}\n{:?}", records.entities[i], again.entities[i]);
                }

                wrong.push(format!(
                    "{}: records differ at {:?} ({} and {} entities)",
                    entry.display(),
                    at.map(|i| &records.entities[i].name),
                    records.entities.len(),
                    again.entities.len()
                ));
            }
            Err(error) => wrong.push(format!("{}: {error:?}", entry.display())),
        }
    }

    assert!(exported >= 95, "only {exported} units export");
    assert!(
        wrong.is_empty(),
        "{} of {exported}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    let _ = Path::new("");
}

#[test]
fn damaged_bytes_are_not_records() {
    let entry = stdlib().join("Hash_Table/module.jai");
    let records = export_unit(options(), Arc::new(NativeFs), &entry).expect("exports");
    let bytes = codec::encode(&records);

    assert!(codec::decode(&bytes).is_some());

    // Every cut short of the whole, and a byte of a wrong magic, is a miss.
    for cut in (0..bytes.len()).step_by(97) {
        assert!(codec::decode(&bytes[..cut]).is_none(), "cut at {cut}");
    }

    let mut wrong = bytes.clone();

    wrong[0] ^= 1;
    assert!(codec::decode(&wrong).is_none());

    let mut longer = bytes;

    longer.push(0);
    assert!(codec::decode(&longer).is_none());
}
