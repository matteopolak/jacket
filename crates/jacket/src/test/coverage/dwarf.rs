//! Reading debug info: which lines a block of a `jaic -coverage` program holds. See `mod.rs`.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{Blocks, Files};


/// The file that holds a program's debug info: the `.dSYM` next to it on macOS.
pub(super) fn debug_file(program: &Path) -> PathBuf {
    let name = program.file_name().unwrap_or_default();
    let mut dsym = program.as_os_str().to_owned();

    dsym.push(".dSYM/Contents/Resources/DWARF");
    let dsym = PathBuf::from(dsym).join(name);

    if dsym.is_file() {
        dsym
    } else {
        program.to_path_buf()
    }
}

/// `llvm-dwarfdump` as the toolchain lookup finds an LLVM program: the LLVM installs jaic knows
/// (`jacket_config::llvm::bin_dirs`, which `LLVM_PREFIX` leads), then `PATH`.
pub(super) fn find_dwarfdump() -> Result<PathBuf, String> {
    crate::toolchain::lookup()
        .llvm_tool("llvm-dwarfdump")
        .ok_or_else(|| {
            format!(
                "{}, or set LLVM_PREFIX",
                crate::prerequisite::missing(
                    &jaic_toolchain::package::Need::Clang,
                    "llvm-dwarfdump",
                    "jacket test --coverage"
                )
            )
        })
}

/// A row of a DWARF line table.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Row {
    pub address: u64,
    pub line: u32,
    pub path: String,
    pub ends_sequence: bool,
}

pub(super) fn line_table(dwarfdump: &Path, debug_file: &Path) -> Result<Vec<Row>, String> {
    let output = std::process::Command::new(dwarfdump)
        .args(["--debug-info", "--recurse-depth=0", "--debug-line"])
        .arg(debug_file)
        .output()
        .map_err(|e| {
            crate::prerequisite::spawn_error(
                &e,
                &jaic_toolchain::package::Need::Clang,
                &dwarfdump.display().to_string(),
                "jacket test --coverage",
            )
        })?;

    if !output.status.success() {
        return Err(format!(
            "`llvm-dwarfdump` failed on {}: {}",
            debug_file.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    Ok(parse_line_table(&String::from_utf8_lossy(&output.stdout)))
}

/// The text between the first and last `"` of `text`.
fn quoted(text: &str) -> Option<&str> {
    let start = text.find('"')? + 1;
    let end = text.rfind('"')?;

    (end >= start).then(|| &text[start..end])
}

/// The number in `name[ 3]` style text, after `prefix`.
fn index_after(text: &str, prefix: &str) -> Option<u32> {
    let rest = text.strip_prefix(prefix)?;
    rest.split(']').next()?.trim().parse().ok()
}

/// The rows of every line table in `llvm-dwarfdump --debug-info --recurse-depth=0 --debug-line`
/// output, by address (a row that ends a sequence before others at its address).
///
/// Directory 0 of a DWARF 4 table is not listed: it is the compile unit's `DW_AT_comp_dir`, found
/// through the unit's `DW_AT_stmt_list` (the offset of its table). A relative directory is below
/// that folder too.
pub(super) fn parse_line_table(text: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    // The compile folder of each line table, by the table's offset.
    let mut compile_dirs: BTreeMap<u64, String> = BTreeMap::new();
    let mut stmt_list = None;
    let mut compile_dir = String::new();
    let mut directories: BTreeMap<u32, String> = BTreeMap::new();
    let mut files: BTreeMap<u32, (String, u32)> = BTreeMap::new();
    let mut pending = None;

    for line in text.lines() {
        let line = line.trim_start();

        if line.starts_with("DW_TAG_compile_unit") || line.contains(": DW_TAG_compile_unit") {
            stmt_list = None;
        } else if let Some(offset) = line.strip_prefix("DW_AT_stmt_list") {
            stmt_list = offset
                .trim()
                .trim_matches(['(', ')'])
                .strip_prefix("0x")
                .and_then(|hex| u64::from_str_radix(hex, 16).ok());
        } else if let Some(dir) = line.strip_prefix("DW_AT_comp_dir").and_then(quoted) {
            if let Some(offset) = stmt_list {
                compile_dirs.insert(offset, dir.to_string());
            }
        } else if let Some(offset) = line.strip_prefix("debug_line[") {
            directories.clear();
            files.clear();
            pending = None;
            compile_dir = offset
                .trim_end_matches(']')
                .strip_prefix("0x")
                .and_then(|hex| u64::from_str_radix(hex, 16).ok())
                .and_then(|offset| compile_dirs.get(&offset))
                .cloned()
                .unwrap_or_default();

            // A DWARF 5 table lists directory 0 itself, which replaces this.
            if !compile_dir.is_empty() {
                directories.insert(0, compile_dir.clone());
            }
        } else if let Some(index) = index_after(line, "include_directories[") {
            if let Some(path) = quoted(line) {
                directories.insert(index, path.to_string());
            }
        } else if let Some(index) = index_after(line, "file_names[") {
            pending = Some(index);
            files.entry(index).or_default();
        } else if let Some(name) = line.strip_prefix("name:").and_then(quoted) {
            if let Some(file) = pending.and_then(|p| files.get_mut(&p)) {
                file.0 = name.to_string();
            }
        } else if let Some(dir) = line.strip_prefix("dir_index:") {
            if let Some(file) = pending.and_then(|p| files.get_mut(&p)) {
                file.1 = dir.trim().parse().unwrap_or(0);
            }
        } else if line.starts_with("0x") {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let [
                address,
                number,
                _column,
                file,
                _isa,
                _discriminator,
                flags @ ..,
            ] = &fields[..]
            else {
                continue;
            };
            let (Ok(address), Ok(number), Ok(file)) = (
                u64::from_str_radix(address.trim_start_matches("0x"), 16),
                number.parse(),
                file.parse::<u32>(),
            ) else {
                continue;
            };
            let (name, directory) = files.get(&file).cloned().unwrap_or(("?".into(), 0));
            let path = match directories.get(&directory) {
                Some(base) if !name.starts_with('/') && !base.is_empty() => {
                    format!("{base}/{name}")
                }
                _ => name,
            };
            let path = if path.starts_with('/') || compile_dir.is_empty() {
                path
            } else {
                format!("{compile_dir}/{path}")
            };

            rows.push(Row {
                address,
                line: number,
                path,
                ends_sequence: flags.contains(&"end_sequence"),
            });
        }
    }

    rows.sort_by_key(|r| (r.address, !r.ends_sequence));
    rows
}

/// How often the lines of the code that ran ran, and the function entries.
pub(super) struct Counted {
    /// The most any block of a function that holds a line ran, added up over the functions that
    /// hold it (the instances of a polymorphic procedure, a macro used twice).
    pub lines: Files,
    /// How often the functions whose entry is at a line were called, by that line.
    pub entries: Files,
}

/// The lines each file has that some block holds. A block runs from its address to the next
/// block's; its lines are those of the row in force at its start and of every row that starts
/// inside it. A function runs from one entry block to the next, and holds a line as often as
/// its busiest block that holds it. `wanted` maps a path to the file to report, or `None` to
/// skip it.
pub(super) fn block_lines(
    rows: &[Row],
    blocks: &Blocks,
    mut wanted: impl FnMut(&str) -> Option<PathBuf>,
) -> Counted {
    let mut paths: Vec<PathBuf> = Vec::new();
    // Which file each path of the line table is, found once.
    let by_path: Vec<Option<usize>> = {
        let mut names: BTreeMap<&str, Option<usize>> = BTreeMap::new();

        rows.iter()
            .map(|row| {
                *names.entry(row.path.as_str()).or_insert_with(|| {
                    wanted(&row.path).map(|file| {
                        paths.push(file);
                        paths.len() - 1
                    })
                })
            })
            .collect()
    };
    // The lines of the function being read, by file and line.
    let mut function: BTreeMap<(usize, u32), u64> = BTreeMap::new();
    let mut lines: BTreeMap<(usize, u32), u64> = BTreeMap::new();
    let mut entries: BTreeMap<(usize, u32), u64> = BTreeMap::new();
    let starts: Vec<u64> = blocks.keys().copied().collect();

    for (i, (&address, block)) in blocks.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(address + 1);
        let first = rows
            .partition_point(|r| r.address <= address)
            .saturating_sub(1);

        if block.entry {
            for (key, count) in std::mem::take(&mut function) {
                *lines.entry(key).or_default() += count;
            }

            if let Some(row) = rows.get(first)
                && row.line != 0
                && !row.ends_sequence
                && let Some(file) = by_path[first]
            {
                *entries.entry((file, row.line)).or_default() += block.count;
            }
        }

        for (n, row) in rows.iter().enumerate().skip(first) {
            if n != first && row.address >= end {
                break;
            }

            if row.line == 0 || row.ends_sequence {
                continue;
            }

            if let Some(file) = by_path[n] {
                let seen = function.entry((file, row.line)).or_default();

                *seen = (*seen).max(block.count);
            }
        }
    }

    for (key, count) in function {
        *lines.entry(key).or_default() += count;
    }

    let collect = |counted: BTreeMap<(usize, u32), u64>| {
        let mut files = Files::new();

        for ((file, line), count) in counted {
            *files
                .entry(paths[file].clone())
                .or_default()
                .entry(line)
                .or_default() += count;
        }

        files
    };

    Counted {
        lines: collect(lines),
        entries: collect(entries),
    }
}

/// The lines of each block that ran, one slice per block, by the position of the block among
/// the program's blocks by address.
pub(super) struct Sites {
    /// The file of each site.
    pub paths: Vec<PathBuf>,
    /// The distinct `(file, line)` pairs that some block that ran holds, in `paths` indexes.
    pub keys: Vec<(usize, u32)>,
    /// `starts[b]..starts[b + 1]` are the entries of `ids` of block `b`.
    pub starts: Vec<u32>,
    /// Indexes into `keys`. A block that never ran has none.
    pub ids: Vec<u32>,
}

impl Sites {
    /// The lines (as indexes into `keys`) block number `block` holds.
    pub(super) fn of(&self, block: usize) -> &[u32] {
        &self.ids[self.starts[block] as usize..self.starts[block + 1] as usize]
    }
}

/// Which lines of the files to report each block that ran holds, by the same rule as
/// `block_lines`: a block holds the line of the row in force at its start and of every row that
/// starts inside it.
pub(super) fn block_sites(
    rows: &[Row],
    blocks: &Blocks,
    mut wanted: impl FnMut(&str) -> Option<PathBuf>,
) -> Sites {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut names: BTreeMap<&str, Option<usize>> = BTreeMap::new();
    let by_path: Vec<Option<usize>> = rows
        .iter()
        .map(|row| {
            *names.entry(row.path.as_str()).or_insert_with(|| {
                wanted(&row.path).map(|file| {
                    paths.push(file);
                    paths.len() - 1
                })
            })
        })
        .collect();
    let starts: Vec<u64> = blocks.keys().copied().collect();
    let mut key_of: BTreeMap<(usize, u32), u32> = BTreeMap::new();
    let mut keys = Vec::new();
    let mut offsets = Vec::with_capacity(starts.len() + 1);
    let mut ids = Vec::new();

    for (i, (&address, block)) in blocks.iter().enumerate() {
        offsets.push(ids.len() as u32);

        if block.count == 0 {
            continue;
        }

        let end = starts.get(i + 1).copied().unwrap_or(address + 1);
        let first = rows
            .partition_point(|r| r.address <= address)
            .saturating_sub(1);
        let from = ids.len();

        for (n, row) in rows.iter().enumerate().skip(first) {
            if n != first && row.address >= end {
                break;
            }

            if row.line == 0 || row.ends_sequence {
                continue;
            }

            if let Some(file) = by_path[n] {
                let next = key_of.len() as u32;
                let id = *key_of.entry((file, row.line)).or_insert_with(|| {
                    keys.push((file, row.line));
                    next
                });

                ids.push(id);
            }
        }

        ids[from..].sort_unstable();

        // A block that holds a line twice names it once.
        let mut kept = from;

        for n in from..ids.len() {
            if n == from || ids[n] != ids[n - 1] {
                ids[kept] = ids[n];
                kept += 1;
            }
        }

        ids.truncate(kept);
    }

    offsets.push(ids.len() as u32);
    Sites {
        paths,
        keys,
        starts: offsets,
        ids,
    }
}

#[cfg(test)]
mod tests {
    use super::super::Block;
    use super::*;

    const TABLE: &str = r#"
debug_line[0x00000000]
Line table prologue:
    version: 5
include_directories[  0] = "/src"
include_directories[  1] = "/other"
file_names[  0]:
           name: "a.jai"
      dir_index: 0
file_names[  1]:
           name: "b.jai"
      dir_index: 1
file_names[  2]:
           name: "/abs/c.jai"
      dir_index: 0
Address            Line   Column File   ISA Discriminator OpIndex Flags
------------------ ------ ------ ------ --- ------------- ------- -------------
0x0000000000001010      7      1      1   0             0       0  is_stmt
0x0000000000001000      3      1      0   0             0       0  is_stmt prologue_end
0x0000000000001020      9      1      2   0             0       0  is_stmt
0x0000000000001030      9      1      2   0             0       0  is_stmt end_sequence
"#;

    fn everything(path: &str) -> Option<PathBuf> {
        Some(PathBuf::from(path))
    }

    fn block(count: u64, entry: bool) -> Block {
        Block {
            count,
            entry,
        }
    }

    #[test]
    fn line_tables_give_paths_lines_and_sequence_ends() {
        let rows = parse_line_table(TABLE);
        let summary: Vec<_> = rows
            .iter()
            .map(|r| (r.address, r.line, r.path.as_str(), r.ends_sequence))
            .collect();

        assert_eq!(
            summary,
            [
                (0x1000, 3, "/src/a.jai", false),
                (0x1010, 7, "/other/b.jai", false),
                (0x1020, 9, "/abs/c.jai", false),
                (0x1030, 9, "/abs/c.jai", true),
            ]
        );
    }

    #[test]
    fn a_line_has_the_count_of_the_block_that_holds_it() {
        let rows = parse_line_table(TABLE);
        let blocks: Blocks = [
            (0x1000, block(4, true)),
            (0x1010, block(0, false)),
            (0x1020, block(0, false)),
        ]
        .into();
        let counted = block_lines(&rows, &blocks, everything);
        let a = &counted.lines[Path::new("/src/a.jai")];
        let b = &counted.lines[Path::new("/other/b.jai")];
        let c = &counted.lines[Path::new("/abs/c.jai")];

        assert_eq!((a[&3], b[&7], c[&9]), (4, 0, 0));
        // The one function was entered four times, at the line of its first row.
        assert_eq!(counted.entries[Path::new("/src/a.jai")][&3], 4);
        assert_eq!(counted.entries.len(), 1);
    }

    #[test]
    fn a_function_holds_a_line_as_often_as_its_busiest_block_and_functions_add_up() {
        let rows = parse_line_table(TABLE);
        // Two functions hold the lines of b.jai: one runs them 2 and 5 times in two blocks of
        // its own, the other 3 times.
        let blocks: Blocks = [
            (0x1000, block(1, true)),
            (0x1010, block(2, false)),
            (0x1018, block(5, false)),
            (0x1020, block(3, true)),
        ]
        .into();
        let rows: Vec<Row> = rows
            .into_iter()
            .chain([Row {
                address: 0x1018,
                line: 7,
                path: "/other/b.jai".into(),
                ends_sequence: false,
            }])
            .collect();
        let mut rows = rows;

        rows.sort_by_key(|r| (r.address, !r.ends_sequence));
        let counted = block_lines(&rows, &blocks, everything);

        assert_eq!(counted.lines[Path::new("/other/b.jai")][&7], 5);
        assert_eq!(counted.lines[Path::new("/abs/c.jai")][&9], 3);
    }

    #[test]
    fn a_block_also_holds_the_rows_that_start_inside_it() {
        let rows = parse_line_table(TABLE);
        // One block from 0x1000 to the end holds the lines of every row after the first.
        let blocks: Blocks = [(0x1000, block(2, true)), (0x1040, block(0, false))].into();
        let counted = block_lines(&rows, &blocks, everything);

        assert_eq!(counted.lines[Path::new("/other/b.jai")][&7], 2);
        assert_eq!(counted.lines[Path::new("/abs/c.jai")][&9], 2);
    }

    #[test]
    fn a_block_that_ran_lists_the_lines_it_holds_and_one_that_did_not_lists_none() {
        let rows = parse_line_table(TABLE);
        let blocks: Blocks = [
            (0x1000, block(4, true)),
            (0x1010, block(0, false)),
            (0x1020, block(1, false)),
            (0x1030, block(1, false)),
        ]
        .into();
        let sites = block_sites(&rows, &blocks, everything);
        let lines = |block: usize| -> Vec<(PathBuf, u32)> {
            sites
                .of(block)
                .iter()
                .map(|&id| {
                    let (file, line) = sites.keys[id as usize];

                    (sites.paths[file].clone(), line)
                })
                .collect()
        };

        assert_eq!(lines(0), [(PathBuf::from("/src/a.jai"), 3)]);
        assert!(lines(1).is_empty(), "it never ran");
        assert_eq!(lines(2), [(PathBuf::from("/abs/c.jai"), 9)]);
        // The block at 0x1030 starts where a sequence ends.
        assert!(lines(3).is_empty());
    }

    #[test]
    fn a_block_holding_rows_inside_it_lists_each_line_once() {
        let rows = parse_line_table(TABLE);
        let blocks: Blocks = [(0x1000, block(2, true)), (0x1040, block(0, false))].into();
        let sites = block_sites(&rows, &blocks, everything);

        assert_eq!(sites.of(0).len(), 3, "a.jai:3, b.jai:7 and c.jai:9");
        assert_eq!(sites.keys.len(), 3);
    }

    #[test]
    fn unwanted_files_are_left_out() {
        let rows = parse_line_table(TABLE);
        let blocks: Blocks = [(0x1000, block(1, true)), (0x1040, block(1, false))].into();
        let counted = block_lines(&rows, &blocks, |path| {
            path.starts_with("/src").then(|| PathBuf::from(path))
        });

        assert_eq!(counted.lines.len(), 1);
    }

    #[test]
    fn a_dwarf_4_table_finds_directory_0_and_relative_folders_in_the_compile_folder() {
        let text = r#"
.debug_info contents:
0x0000000b: DW_TAG_compile_unit
              DW_AT_name	("/work/main.jai")
              DW_AT_stmt_list	(0x00000000)
              DW_AT_comp_dir	("/work")

.debug_line contents:
debug_line[0x00000000]
Line table prologue:
    version: 4
include_directories[  1] = "lib"
include_directories[  2] = "/abs"
file_names[  1]:
           name: "main.jai"
      dir_index: 0
file_names[  2]:
           name: "util.jai"
      dir_index: 1
file_names[  3]:
           name: "x.jai"
      dir_index: 2

Address            Line   Column File   ISA Discriminator OpIndex Flags
------------------ ------ ------ ------ --- ------------- ------- -------------
0x0000000000001000      1      0      1   0             0       0  is_stmt
0x0000000000001010      2      0      2   0             0       0  is_stmt
0x0000000000001020      3      0      3   0             0       0  is_stmt
0x0000000000001030      3      0      3   0             0       0  is_stmt end_sequence
"#;
        let paths: Vec<String> = parse_line_table(text).into_iter().map(|r| r.path).collect();

        assert_eq!(
            paths,
            [
                "/work/main.jai",
                "/work/lib/util.jai",
                "/abs/x.jai",
                "/abs/x.jai"
            ]
        );
    }
}
