//! Deterministic seed sweep for the introspection fuzzer and the
//! `contract-records.jai` field-coverage audit.

use std::collections::BTreeMap;

use jai_fuzz_harness::introspection::{check_introspection, coverage};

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

/// Every record type and field the contract declares is produced by some program here, or
/// listed in `never_produced.txt` with the reason.
#[test]
fn contract_records_are_all_produced() {
    let seeds: Vec<Vec<u8>> = (0u64..8).map(seed_bytes).collect();
    let coverage = coverage(&seeds);
    let problems = coverage.problems();

    eprintln!("{}", coverage.summary());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
