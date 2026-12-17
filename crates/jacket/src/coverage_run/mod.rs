//! What a program built with `jaic -coverage` leaves behind: the run file each process writes
//! at exit ([`parse_run`]), and in [`lines`] the DWARF line table that turns its blocks into
//! source lines. `jacket test --coverage` builds its report from these.
use std::collections::BTreeMap;
use std::path::PathBuf;

pub mod lines;

/// A basic block of a program: how often it ran, and whether it is the entry of a function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub count: u64,
    pub entry: bool,
}

/// The blocks of a program, by link-time address.
pub type Blocks = BTreeMap<u64, Block>;

/// The lines of each source file, and how often they ran.
pub type Files = BTreeMap<PathBuf, BTreeMap<u32, u64>>;

/// Runs of rows of a program's block table, first and last included.
pub type Rows = Vec<(u32, u32)>;

/// A test a native process reported, and the blocks that ran in it.
#[derive(Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub rows: Rows,
}

/// What a native process ran of its program.
#[derive(Debug, PartialEq, Eq)]
pub struct Native {
    pub program: PathBuf,
    pub blocks: Blocks,
    pub order: Vec<u64>,
    pub sections: Vec<Section>,
}

/// What an interpreted process ran.
#[derive(Debug, PartialEq, Eq)]
pub struct Interpreted {
    pub files: Files,
    /// The lines each test ran, by name and file.
    pub tests: Vec<(String, BTreeMap<PathBuf, Vec<u32>>)>,
}

/// What a process ran: the blocks of a native program, or the lines of an interpreted one.
#[derive(Debug, PartialEq, Eq)]
pub enum Run {
    Blocks(Native),
    Lines(Interpreted),
}

/// Adds `n` to a hit count, which stops at the largest count a file can hold.
pub(crate) fn add_count(count: &mut u64, n: u64) {
    *count = count.saturating_add(n);
}

/// The file a process wrote on exit. A program built with `jaic -coverage` writes
/// `jaic-coverage 2`, `exe PATH`, then per module `module N` and an `address entry count` line per
/// block, then for each test the runner marked `test NAME` and the rows of that table (counting
/// from 0) that ran in it, as runs `3-9` and single rows. An interpreted program
/// (`jaic -interp -coverage`) writes `jaic-coverage 2`, `interp`, then a `file PATH` line and a
/// `line count` line for each line of it, and per test `test NAME` with a `file PATH` line and
/// the lines of that file that ran in it as runs. Files of version 1 have no tests.
pub fn parse_run(text: &str) -> Option<Run> {
    let mut lines = text.lines();

    lines.next()?.starts_with("jaic-coverage").then_some(())?;
    let mut program = None;
    let mut blocks = Blocks::new();
    let mut order = Vec::new();
    let mut files = Files::new();
    let mut interp = false;
    let mut file: Option<PathBuf> = None;
    let mut sections: Vec<Section> = Vec::new();
    let mut tests: Vec<(String, BTreeMap<PathBuf, Vec<u32>>)> = Vec::new();
    // Whether the lines are those of a test.
    let mut in_test = false;

    for line in lines {
        if let Some(name) = line.strip_prefix("test ") {
            in_test = true;
            file = None;

            if interp {
                tests.push((name.to_string(), BTreeMap::new()));
            } else {
                sections.push(Section {
                    name: name.to_string(),
                    rows: Vec::new(),
                });
            }
        } else if in_test && interp {
            if let Some(path) = line.strip_prefix("file ") {
                file = Some(PathBuf::from(path));
            } else {
                let by_file = &mut tests.last_mut()?.1;

                parse_lines(line, by_file.entry(file.clone()?).or_default())?;
            }
        } else if in_test {
            parse_rows(line, order.len(), &mut sections.last_mut()?.rows)?;
        } else if let Some(path) = line.strip_prefix("exe ") {
            program = Some(PathBuf::from(path.trim()));
        } else if line == "interp" {
            interp = true;
        } else if let Some(path) = line.strip_prefix("file ") {
            file = Some(PathBuf::from(path));
        } else if interp {
            let (number, count) = line.split_once(' ')?;
            let counts = files.entry(file.clone()?).or_default();

            add_count(
                counts.entry(number.parse().ok()?).or_default(),
                count.parse::<u64>().ok()?,
            );
        } else if !line.starts_with("module ") {
            let mut fields = line.split_whitespace();
            let address = u64::from_str_radix(fields.next()?, 16).ok()?;
            let entry = fields.next()? != "0";
            let count: u64 = fields.next()?.parse().ok()?;
            let block: &mut Block = blocks.entry(address).or_default();

            add_count(&mut block.count, count);
            block.entry |= entry;
            order.push(address);
        }
    }

    if interp {
        Some(Run::Lines(Interpreted {
            files,
            tests,
        }))
    } else {
        Some(Run::Blocks(Native {
            program: program?,
            blocks,
            order,
            sections,
        }))
    }
}

/// Adds the runs of rows in `text` (`3-9 12`) to `into`; they must be below `limit`.
fn parse_rows(text: &str, limit: usize, into: &mut Rows) -> Option<()> {
    for token in text.split_whitespace() {
        let (first, last) = if let Some((first, last)) = token.split_once('-') {
            (first.parse::<u32>().ok()?, last.parse::<u32>().ok()?)
        } else {
            let row = token.parse::<u32>().ok()?;

            (row, row)
        };

        if first > last || last as usize >= limit {
            return None;
        }

        into.push((first, last));
    }

    Some(())
}

/// Adds the lines in `text` (`3-9 12`) to `into`.
fn parse_lines(text: &str, into: &mut Vec<u32>) -> Option<()> {
    let mut rows = Rows::new();

    // A line number is at most this: more cannot be a source file.
    parse_rows(text, 1 << 24, &mut rows)?;
    into.extend(rows.into_iter().flat_map(|(first, last)| first..=last));
    Some(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const RUN: &str = "jaic-coverage 1\nexe /w/tests\nmodule 3\n1000 1 7\n1010 0 0\n1020 0 1\n";

    #[test]
    fn counts_that_add_past_the_largest_count_stop_there() {
        let max = u64::MAX;
        let text = format!("jaic-coverage 1\nexe /w/tests\nmodule 3\n1000 1 {max}\n1000 1 5\n");
        let Some(Run::Blocks(native)) = parse_run(&text) else {
            panic!("not a native run");
        };

        assert_eq!(native.blocks[&0x1000].count, max);

        let text = format!("jaic-coverage 1\ninterp\nfile /w/a.jai\n3 {max}\n3 1\n");
        let Some(Run::Lines(lines)) = parse_run(&text) else {
            panic!("not an interpreted run");
        };

        assert_eq!(lines.files[Path::new("/w/a.jai")][&3], max);
    }

    #[test]
    fn a_run_file_lists_blocks_and_how_often_they_ran() {
        let Some(Run::Blocks(native)) = parse_run(RUN) else {
            panic!("not a native run");
        };

        assert_eq!(native.program, PathBuf::from("/w/tests"));
        assert_eq!(native.order, [0x1000, 0x1010, 0x1020]);
        assert!(native.sections.is_empty());
        assert_eq!(
            native.blocks.into_iter().collect::<Vec<_>>(),
            [
                (
                    0x1000,
                    Block {
                        count: 7,
                        entry: true
                    }
                ),
                (
                    0x1010,
                    Block {
                        count: 0,
                        entry: false
                    }
                ),
                (
                    0x1020,
                    Block {
                        count: 1,
                        entry: false
                    }
                )
            ]
        );
        assert!(parse_run("something else\n").is_none());
        assert!(
            parse_run("jaic-coverage 1\n1000 1 1\n").is_none(),
            "no exe line"
        );
    }

    #[test]
    fn an_interpreted_run_lists_the_lines_of_its_files() {
        let text = "jaic-coverage 1\ninterp\nfile /p/a.jai\n3 2\n4 0\nfile /p/b.jai\n1 7\n";
        let Some(Run::Lines(run)) = parse_run(text) else {
            panic!("not an interpreted run");
        };
        let files = run.files;

        assert!(run.tests.is_empty());
        assert_eq!(
            files[Path::new("/p/a.jai")],
            BTreeMap::from([(3, 2), (4, 0)])
        );
        assert_eq!(files[Path::new("/p/b.jai")], BTreeMap::from([(1, 7)]));
        assert!(
            parse_run("jaic-coverage 1\ninterp\n3 2\n").is_none(),
            "a line before any file"
        );
    }

    #[test]
    fn a_native_run_lists_the_rows_each_test_ran() {
        let text = format!("{RUN}test a\n0-1\ntest b one\n2 0\ntest c\n");
        let Some(Run::Blocks(native)) = parse_run(&text) else {
            panic!("not a native run");
        };

        assert_eq!(
            native.sections,
            [
                Section {
                    name: "a".into(),
                    rows: vec![(0, 1)]
                },
                Section {
                    name: "b one".into(),
                    rows: vec![(2, 2), (0, 0)]
                },
                Section {
                    name: "c".into(),
                    rows: vec![]
                },
            ]
        );
        assert!(
            parse_run(&format!("{RUN}test a\n0-3\n")).is_none(),
            "a row past the table"
        );
        assert!(
            parse_run(&format!("{RUN}test a\n2-1\n")).is_none(),
            "a run that ends before it starts"
        );
        assert!(parse_run(&format!("{RUN}test a\nx\n")).is_none());
    }

    #[test]
    fn an_interpreted_run_lists_the_lines_each_test_ran() {
        let text = "jaic-coverage 2\ninterp\nfile /p/a.jai\n3 2\ntest one\nfile /p/a.jai\n3-5 9\nfile /p/b.jai\n1\ntest two\n";
        let Some(Run::Lines(run)) = parse_run(text) else {
            panic!("not an interpreted run");
        };

        assert_eq!(run.files[Path::new("/p/a.jai")], BTreeMap::from([(3, 2)]));
        assert_eq!(run.tests.len(), 2);
        assert_eq!(run.tests[0].0, "one");
        assert_eq!(run.tests[0].1[Path::new("/p/a.jai")], [3, 4, 5, 9]);
        assert_eq!(run.tests[0].1[Path::new("/p/b.jai")], [1]);
        assert_eq!(run.tests[1], ("two".to_string(), BTreeMap::new()));
        assert!(
            parse_run("jaic-coverage 2\ninterp\ntest t\n3\n").is_none(),
            "lines before a file"
        );
    }
}
