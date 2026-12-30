//! The stretches in which one text differs from another, for `DocMap::between`.

/// One edited stretch: `old` in the old text became `new` in the new one (byte ranges).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Hunk {
    pub(super) old: (usize, usize),
    pub(super) new: (usize, usize),
}

/// Edits farther apart than this many line edits are taken as one stretch: finding them all
/// costs time in proportion to the count, and that many pending edits are rare.
const MAX_LINE_EDITS: usize = 64;

/// The edited stretches between `old` and `new`: the common prefix and suffix, and between
/// them the lines both share (so two separate edits keep what lies between them), each
/// remaining stretch narrowed to the bytes that differ.
pub(super) fn hunks(old: &[u8], new: &[u8]) -> Vec<Hunk> {
    if old == new {
        return Vec::new();
    }

    let (prefix, suffix) = common_text_ends(old, new);
    let (old_mid, new_mid) = ((prefix, old.len() - suffix), (prefix, new.len() - suffix));
    let old_lines = lines(old, old_mid);
    let new_lines = lines(new, new_mid);

    match line_hunks((old, &old_lines, old_mid.1), (new, &new_lines, new_mid.1)) {
        Some(hunks) => hunks.into_iter().map(|h| narrow(old, new, h)).collect(),
        None => vec![Hunk {
            old: old_mid,
            new: new_mid,
        }],
    }
}

/// The lengths of the longest common prefix of `old` and `new` and of the longest common
/// suffix of what follows it.
pub(crate) fn common_ends<T: PartialEq>(old: &[T], new: &[T]) -> (usize, usize) {
    let prefix = common_prefix(old, new);

    (prefix, common_suffix(&old[prefix..], &new[prefix..]))
}

/// `common_ends` of two texts, on character boundaries of both: two characters can share their
/// first or last bytes and still differ.
pub(crate) fn common_text_ends(old: &[u8], new: &[u8]) -> (usize, usize) {
    let inside = |text: &[u8], at: usize| text.get(at).is_some_and(|byte| byte & 0xC0 == 0x80);
    let mut prefix = common_prefix(old, new);

    while prefix > 0 && (inside(old, prefix) || inside(new, prefix)) {
        prefix -= 1;
    }

    let mut suffix = common_suffix(&old[prefix..], &new[prefix..]);

    // What follows the edge is the same in both.
    while suffix > 0 && inside(old, old.len() - suffix) {
        suffix -= 1;
    }

    (prefix, suffix)
}

// Both compare a block at a time: a document is hundreds of kilobytes, and comparing slices of
// bytes or integers is a `memcmp`.
const BLOCK: usize = 128;

fn common_prefix<T: PartialEq>(old: &[T], new: &[T]) -> usize {
    let room = old.len().min(new.len());
    let mut prefix = 0;

    while prefix + BLOCK <= room && old[prefix..prefix + BLOCK] == new[prefix..prefix + BLOCK] {
        prefix += BLOCK;
    }

    prefix
        + old[prefix..room]
            .iter()
            .zip(&new[prefix..room])
            .take_while(|(a, b)| a == b)
            .count()
}

fn common_suffix<T: PartialEq>(old: &[T], new: &[T]) -> usize {
    let room = old.len().min(new.len());
    let (old_end, new_end) = (old.len(), new.len());
    let mut suffix = 0;

    while suffix + BLOCK <= room
        && old[old_end - suffix - BLOCK..old_end - suffix]
            == new[new_end - suffix - BLOCK..new_end - suffix]
    {
        suffix += BLOCK;
    }

    suffix
        + old[..old_end - suffix]
            .iter()
            .rev()
            .zip(new[..new_end - suffix].iter().rev())
            .take_while(|(a, b)| a == b)
            .count()
}

/// A line as its byte range, newline included, and a hash of its bytes.
type Line = (usize, usize, u64);

/// The lines of `text[range]`, each with its newline, as byte ranges with a hash of their
/// bytes.
fn lines(text: &[u8], (start, end): (usize, usize)) -> Vec<Line> {
    use std::hash::Hasher;
    let mut out = Vec::new();
    let mut at = start;

    while at < end {
        let stop = text[at..end]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(end, |n| at + n + 1);
        let mut h = jaic::fxhash::FxHasher::default();

        h.write(&text[at..stop]);
        out.push((at, stop, h.finish()));
        at = stop;
    }

    out
}

/// The stretches of lines that differ between `old_lines` and `new_lines` (lines of `old` and
/// `new` that end at `old_end` and `new_end`), by a shortest edit script (Myers' algorithm). `None` when that takes more than
/// `MAX_LINE_EDITS` line edits.
fn line_hunks(
    (old, old_lines, old_end): (&[u8], &[Line], usize),
    (new, new_lines, new_end): (&[u8], &[Line], usize),
) -> Option<Vec<Hunk>> {
    let (n, m) = (old_lines.len() as isize, new_lines.len() as isize);
    let same = |x: isize, y: isize| {
        let (a, b) = (old_lines[x as usize], new_lines[y as usize]);
        a.2 == b.2 && old[a.0..a.1] == new[b.0..b.1]
    };
    let offset = MAX_LINE_EDITS as isize;
    let at = |k: isize| (k + offset + 1) as usize;
    // `v[k]`: the furthest `x` reached on diagonal `k = x - y`; `trace[d]` is `v` before step d.
    let mut v = vec![0isize; 2 * MAX_LINE_EDITS + 3];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;

    'search: for d in 0..=MAX_LINE_EDITS as isize {
        trace.push(v.clone());
        let mut k = -d;

        while k <= d {
            let mut x = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) {
                v[at(k + 1)]
            } else {
                v[at(k - 1)] + 1
            };
            let mut y = x - k;

            while x < n && y < m && same(x, y) {
                x += 1;
                y += 1;
            }

            v[at(k)] = x;

            if x >= n && y >= m {
                found = Some(d);
                break 'search;
            }

            k += 2;
        }
    }

    let d_end = found?;
    // Walk back from the end, collecting the matched line pairs of each step's snake.
    let mut matched = Vec::new();
    let (mut x, mut y) = (n, m);

    for d in (1..=d_end).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let down = k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]);
        let prev_k = if down {
            k + 1
        } else {
            k - 1
        };
        let (prev_x, prev_y) = (v[at(prev_k)], v[at(prev_k)] - prev_k);
        // The step itself: a line added (down) or removed (right), then the snake.
        let snake_x = if down {
            prev_x
        } else {
            prev_x + 1
        };

        while x > snake_x {
            x -= 1;
            y -= 1;
            matched.push((x, y));
        }

        (x, y) = (prev_x, prev_y);
    }

    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        matched.push((x, y));
    }

    matched.reverse();
    // The gaps between matched lines are the hunks.
    let mut hunks = Vec::new();
    let (mut ox, mut ny) = (0isize, 0isize);

    for (mx, my) in matched.into_iter().chain(std::iter::once((n, m))) {
        if mx > ox || my > ny {
            hunks.push(Hunk {
                old: (
                    line_start(old_lines, ox, old_end),
                    line_start(old_lines, mx, old_end),
                ),
                new: (
                    line_start(new_lines, ny, new_end),
                    line_start(new_lines, my, new_end),
                ),
            });
        }

        (ox, ny) = (mx + 1, my + 1);
    }

    Some(hunks)
}

/// Where line `i` of `lines` starts, or `end` (where they end) when `i` is past them.
fn line_start(lines: &[Line], i: isize, end: usize) -> usize {
    lines.get(i as usize).map_or(end, |line| line.0)
}

/// `h` with the bytes its two sides share at either end left out.
fn narrow(old: &[u8], new: &[u8], h: Hunk) -> Hunk {
    let (prefix, suffix) = common_text_ends(&old[h.old.0..h.old.1], &new[h.new.0..h.new.1]);

    Hunk {
        old: (h.old.0 + prefix, h.old.1 - suffix),
        new: (h.new.0 + prefix, h.new.1 - suffix),
    }
}
