//! Deterministic seed sweep for the introspection fuzzer and the
//! `contract-records.jai` field-coverage audit.

use std::collections::BTreeMap;

use jai_fuzz_harness::introspection::{audit_contract_records, check_introspection};

fn seed_bytes(seed: u64) -> Vec<u8> {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut out = Vec::with_capacity(64);
    for _ in 0..8 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        out.extend_from_slice(&z.to_le_bytes());
    }
    out
}

#[test]
fn report_introspection_violations_across_seeds() {
    let mut by_category: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    let mut inputs: Vec<Vec<u8>> = vec![Vec::new()];
    inputs.extend((0u64..16).map(seed_bytes));
    for bytes in &inputs {
        for v in check_introspection(bytes) {
            let list = by_category.entry(v.category).or_default();
            if list.len() < 2 {
                list.push(v.detail);
            }
        }
    }

    eprintln!("=== Introspection summary (every feature + 16 seeds) ===");
    for (cat, examples) in &by_category {
        eprintln!("  [{cat}] (sample: {})", examples[0]);
    }
    assert!(
        by_category.is_empty(),
        "found {} distinct introspection violation categories: {:?}",
        by_category.len(),
        by_category.keys().collect::<Vec<_>>()
    );
}

#[test]
fn report_contract_records_field_coverage() {
    let seeds: Vec<Vec<u8>> = (0u64..8).map(seed_bytes).collect();
    let seed_slices: Vec<&[u8]> = seeds.iter().map(|v| v.as_slice()).collect();
    let audit = audit_contract_records(&seed_slices);
    let unpopulated = audit.unpopulated();

    eprintln!(
        "=== contract-records.jai Field-Coverage Audit ({} Code_* structs) ===",
        audit.declared.len()
    );
    for (st, fields) in &unpopulated {
        let pop_count = audit.populated.get(st).map_or(0, |s| s.len());
        if pop_count > 0 {
            eprintln!("  {st} (partially populated, missing {}): {:?}", fields.len(), fields);
        }
    }
}
