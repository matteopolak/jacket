//! `jacket test --coverage`'s readers on arbitrary text: the run file a `jaic -coverage` process
//! writes at exit, and `llvm-dwarfdump --debug-line` output, then the step that turns a run's
//! blocks into lines through that table.
//!
//! The input is the run file, a `0xff` byte, then the line table. Every input must read (or be
//! refused) without panicking. A read run's test rows are inside its block table, the table's
//! rows are in address order, and each block's lines are valid indexes into the lines found.
use std::path::PathBuf;

use jacket_dep::coverage_run::lines::{block_lines, block_sites, parse_line_table};
use jacket_dep::coverage_run::{Blocks, Run, parse_run};

pub fn coverage(data: &[u8]) {
    let (run, table) = match data.iter().position(|&b| b == 0xff) {
        Some(at) => (&data[..at], &data[at + 1..]),
        None => (data, &[][..]),
    };
    let rows = parse_line_table(&String::from_utf8_lossy(table));

    assert!(
        rows.windows(2)
            .all(|w| (w[0].address, !w[0].ends_sequence) <= (w[1].address, !w[1].ends_sequence)),
        "line table rows out of order"
    );

    let blocks = match parse_run(&String::from_utf8_lossy(run)) {
        Some(Run::Blocks(native)) => {
            for section in &native.sections {
                for &(first, last) in &section.rows {
                    assert!(
                        first <= last && (last as usize) < native.order.len(),
                        "test `{}` ran rows {first}-{last} of a table of {}",
                        section.name,
                        native.order.len()
                    );
                }
            }

            native.blocks
        }
        Some(Run::Lines(_)) | None => Blocks::new(),
    };
    let wanted = |path: &str| Some(PathBuf::from(path));
    let _ = block_lines(&rows, &blocks, wanted);
    let sites = block_sites(&rows, &blocks, wanted);

    assert_eq!(sites.starts.len(), blocks.len() + 1);

    for block in 0..blocks.len() {
        for &id in sites.of(block) {
            assert!(
                (id as usize) < sites.keys.len(),
                "block {block} names line {id}"
            );
        }
    }

    for &(file, _) in &sites.keys {
        assert!(file < sites.paths.len());
    }
}
