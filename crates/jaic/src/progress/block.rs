//! The block of rows between a build's header and verdict: which row goes where, how a group's
//! members show under its total, and the time no row accounts for.
use super::{Line, Look};

/// Where a row stands in the block: phases in the order a build runs them, the build's output
/// last, anything else (`toolchain`, `sysroot`) first.
pub(super) fn rank(line: &Line) -> u8 {
    match line {
        Line::Info {
            label, ..
        } if label == "output" => 99,
        Line::Info {
            ..
        } => 0,
        Line::Phase {
            label, ..
        } => match label.as_str() {
            "build script" | "build script compile" | "build script other" => 1,
            "workspaces" => 2,
            "front end" => 3,
            "parse" => 4,
            "check" | "type check" => 5,
            "compile-time code" | "programs run" => 6,
            "prepare output" => 7,
            "load backend" => 8,
            "codegen" => 9,
            "link" => 10,
            "unaccounted" => 98,
            _ => 11,
        },
        Line::Detail {
            ..
        }
        | Line::Member {
            ..
        } => 0,
    }
}

/// Where a member stands in its group: the build program's own steps, then a workspace's phases
/// in the order a build runs them.
fn member_rank(label: &str) -> u8 {
    match label {
        "compile" => 0,
        "run" => 1,
        "programs run" => 2,
        "parse" => 3,
        "type check" => 4,
        "compile-time code" => 5,
        "prepare output" => 6,
        "load backend" => 7,
        "codegen" => 8,
        "link" => 9,
        "debug info" => 10,
        _ => 11,
    }
}

/// The rows in display order: a phase's detail rows stay under it, and the members of a group
/// (the build program, a workspace) follow a row for the group, which is their total.
fn ordered(lines: &[Line]) -> Vec<Line> {
    let mut groups: Vec<Vec<Line>> = Vec::new();

    for line in lines {
        match (line, groups.last_mut()) {
            (
                Line::Detail {
                    ..
                },
                Some(group),
            ) => group.push(line.clone()),
            _ => groups.push(vec![line.clone()]),
        }
    }

    // A phase that ran in two places (compile-time code of the build script and of the program)
    // is one row with the total.
    let mut merged: Vec<Vec<Line>> = Vec::new();

    for group in groups {
        let twin = merged.iter().position(|m| same_row(&m[0], &group[0]));

        match (twin, &group[0]) {
            (
                Some(at),
                Line::Phase {
                    seconds: more,
                    note: notes,
                    ..
                }
                | Line::Member {
                    seconds: more,
                    note: notes,
                    ..
                },
            ) => {
                if let Line::Phase {
                    seconds,
                    note,
                    ..
                }
                | Line::Member {
                    seconds,
                    note,
                    ..
                } = &mut merged[at][0]
                {
                    *seconds += more;

                    for text in notes {
                        if !note.contains(text) {
                            note.push(text.clone());
                        }
                    }
                }

                merged[at].extend(group.into_iter().skip(1));
            }
            _ => merged.push(group),
        }
    }

    let (members, plain): (Vec<_>, Vec<_>) = merged
        .into_iter()
        .partition(|group| matches!(group[0], Line::Member { .. }));
    let mut names: Vec<(String, String)> = Vec::new();

    for group in &members {
        if let Line::Member {
            group: name,
            tag,
            ..
        } = &group[0]
            && !names.iter().any(|(known, _)| known == name)
        {
            names.push((name.clone(), tag.clone()));
        }
    }

    let mut blocks: Vec<Vec<Line>> = plain;

    for (name, tag) in names {
        let mut mine: Vec<Vec<Line>> = members
            .iter()
            .filter(|group| matches!(&group[0], Line::Member { group, .. } if *group == name))
            .cloned()
            .collect();

        mine.sort_by_key(|group| match &group[0] {
            Line::Member {
                label, ..
            } => member_rank(label),
            _ => 0,
        });

        let total: f64 = mine
            .iter()
            .map(|group| match &group[0] {
                Line::Member {
                    seconds, ..
                } => *seconds,
                _ => 0.0,
            })
            .sum();
        let mut block = vec![Line::Phase {
            label: name,
            seconds: total,
            note: if tag.is_empty() {
                Vec::new()
            } else {
                vec![tag]
            },
        }];

        for group in mine {
            let mut rows = group.into_iter();

            block.extend(rows.next());
            block.extend(rows.map(|row| match row {
                Line::Detail {
                    label,
                    seconds,
                } => Line::Detail {
                    label: format!("  {label}"),
                    seconds,
                },
                other => other,
            }));
        }

        blocks.push(block);
    }

    // The build program's group (it has a tag) comes first, then the workspaces' in the order
    // their rows began.
    blocks.sort_by_key(|block| match &block[0] {
        Line::Phase {
            note, ..
        } if block.len() > 1 && matches!(block[1], Line::Member { .. }) => {
            if note.is_empty() {
                2
            } else {
                1
            }
        }
        other => rank(other),
    });
    blocks.into_iter().flatten().collect()
}

/// Whether two rows are the same row of the block, so a row that was made twice is one with the
/// total.
fn same_row(a: &Line, b: &Line) -> bool {
    match (a, b) {
        (
            Line::Phase {
                label: x, ..
            },
            Line::Phase {
                label: y, ..
            },
        ) => x == y,
        (
            Line::Member {
                group: gx,
                label: x,
                ..
            },
            Line::Member {
                group: gy,
                label: y,
                ..
            },
        ) => gx == gy && x == y,
        _ => false,
    }
}

/// The seconds of a build of `elapsed` that no row accounts for, when that is worth a row.
///
/// ```
/// use jaic::progress::{Line, unaccounted};
///
/// let row = |seconds| Line::Phase {
///     label: "codegen".into(),
///     seconds,
///     note: Vec::new(),
/// };
///
/// assert_eq!(unaccounted(&[row(0.5)], 10.0), Some(9.5));
/// // A few milliseconds of start-up are not worth a row.
/// assert_eq!(unaccounted(&[row(0.5)], 0.505), None);
/// ```
pub fn unaccounted(lines: &[Line], elapsed: f64) -> Option<f64> {
    let missing = elapsed - covered(lines);

    (missing >= UNACCOUNTED_SECONDS.max(elapsed * UNACCOUNTED_SHARE)).then_some(missing)
}

/// The seconds the block's rows cover: every phase, and every member (a group's row is only
/// their total).
fn covered(lines: &[Line]) -> f64 {
    lines
        .iter()
        .map(|line| match line {
            Line::Phase {
                seconds, ..
            }
            | Line::Member {
                seconds, ..
            } => *seconds,
            _ => 0.0,
        })
        .sum()
}

/// The rows as text, in display order, shares of the time the phase rows add up to.
pub fn render_block(lines: &[Line], look: Look) -> Vec<String> {
    let lines = &ordered(lines);

    let whole: f64 = lines
        .iter()
        .map(|line| match line {
            Line::Phase {
                seconds, ..
            } => *seconds,
            _ => 0.0,
        })
        .sum();

    lines.iter().map(|line| line.render(look, whole)).collect()
}


/// The least time the rows may leave out before an `unaccounted` row says so: the start-up and
/// teardown no phase covers are a few milliseconds, which is not worth a row.
const UNACCOUNTED_SECONDS: f64 = 0.02;

/// ... and the least share of the build that is.
const UNACCOUNTED_SHARE: f64 = 0.03;
