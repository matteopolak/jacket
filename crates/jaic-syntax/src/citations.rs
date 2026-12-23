//! Citations in doc comments: each `[@key, location]` of a `Sources:` (or `Format sources:`) line
//! names a source catalogued in `docs/sources`, and becomes a link to the place it cites.
//!
//! - Code (`code.md`): the file at the catalogued commit, at the line: `[@tsoding/markut,
//!   src/main.jai:40]` goes to `https://github.com/tsoding/markut/blob/<commit>/src/main.jai#L40`.
//! - Videos (`videos.md`): the video at the time, or at the start of a range.
//! - Posts and specs (`posts.md`, `specs.md`): the page.
//!
//! A key the catalogue does not have stays as written.

use std::sync::OnceLock;

use crate::fxhash::HashMap;

const CODE: &str = include_str!("../../../docs/sources/code.md");
const VIDEOS: &str = include_str!("../../../docs/sources/videos.md");
const POSTS: &str = include_str!("../../../docs/sources/posts.md");
const SPECS: &str = include_str!("../../../docs/sources/specs.md");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Code,
    Video,
    Page,
}

#[derive(Clone, Copy, Debug)]
struct Entry<'a> {
    kind: Kind,
    url: &'a str,
    commit: Option<&'a str>,
}

/// The catalogue entries of one or more `docs/sources` files, by key.
struct Catalogue<'a>(HashMap<&'a str, Entry<'a>>);

impl<'a> Catalogue<'a> {
    /// Reads `## key` sections: the first `http` line is the source's URL, a `Commit:` line its
    /// commit.
    fn parse(files: &[(Kind, &'a str)]) -> Self {
        let mut out = HashMap::default();

        for &(kind, text) in files {
            let mut key: Option<&str> = None;
            let mut url: Option<&str> = None;
            let mut commit: Option<&str> = None;
            let mut flush = |key: Option<&'a str>, url: Option<&'a str>, commit| {
                if let (Some(key), Some(url)) = (key, url) {
                    out.insert(
                        key,
                        Entry {
                            kind,
                            url,
                            commit,
                        },
                    );
                }
            };

            for line in text.lines() {
                if let Some(next) = line.strip_prefix("## ") {
                    flush(key, url, commit);
                    (key, url, commit) = (Some(next.trim()), None, None);
                } else if url.is_none()
                    && (line.starts_with("https://") || line.starts_with("http://"))
                {
                    url = Some(line.trim());
                } else if let Some(sha) = line.strip_prefix("Commit:") {
                    commit = Some(sha.trim());
                }
            }

            flush(key, url, commit);
        }

        Self(out)
    }

    fn url(&self, key: &str, location: Option<&str>) -> Option<String> {
        let entry = self.0.get(key)?;
        let location = location.map(str::trim).filter(|l| !l.is_empty());

        Some(match (entry.kind, location) {
            (Kind::Code, Some(location)) => code_url(entry, location),
            (Kind::Video, Some(location)) => video_url(entry.url, location),
            _ => entry.url.to_owned(),
        })
    }
}

fn catalogue() -> &'static Catalogue<'static> {
    static CATALOGUE: OnceLock<Catalogue<'static>> = OnceLock::new();

    CATALOGUE.get_or_init(|| {
        Catalogue::parse(&[
            (Kind::Code, CODE),
            (Kind::Video, VIDEOS),
            (Kind::Page, POSTS),
            (Kind::Page, SPECS),
        ])
    })
}

/// Where the source `key` points at `location` (`path:line`, `h:mm:ss`, or nothing), or `None`
/// when `docs/sources` has no such key.
///
/// ```
/// assert_eq!(jaic_syntax::citations::url("no-such-source", None), None);
/// ```
pub fn url(key: &str, location: Option<&str>) -> Option<String> {
    catalogue().url(key, location)
}

/// `path:line` in a repository at its commit, as the forge shows a line of a file.
fn code_url(entry: &Entry<'_>, location: &str) -> String {
    let (path, line) = match location.rsplit_once(':') {
        Some((path, line)) if line.chars().all(|c| c.is_ascii_digit()) && !line.is_empty() => {
            (path, Some(line))
        }
        _ => (location, None),
    };
    let Some(commit) = entry.commit else {
        return entry.url.to_owned();
    };
    let base = entry.url.trim_end_matches('/');
    let path = encode_path(path.trim_start_matches('/'));
    let file = if base.starts_with("https://gitlab.com/") {
        format!("{base}/-/blob/{commit}/{path}")
    } else if base.starts_with("https://codeberg.org/") {
        format!("{base}/src/commit/{commit}/{path}")
    } else if base.starts_with("https://github.com/") {
        format!("{base}/blob/{commit}/{path}")
    } else {
        return entry.url.to_owned();
    };

    match line {
        Some(line) => format!("{file}#L{line}"),
        None => file,
    }
}

/// A `YouTube` video at the time `location` starts at (`1:02:03`, `5:07`, or a range).
fn video_url(url: &str, location: &str) -> String {
    let start = location.split(['-', '–']).next().unwrap_or(location).trim();
    let mut seconds = 0u64;

    for part in start.split(':') {
        let Ok(n) = part.parse::<u64>() else {
            return url.to_owned();
        };

        seconds = seconds * 60 + n;
    }

    if !url.contains("youtube.com/") && !url.contains("youtu.be/") {
        return url.to_owned();
    }

    let join = if url.contains('?') {
        '&'
    } else {
        '?'
    };

    format!("{url}{join}t={seconds}s")
}

/// A file path as a URL path: characters that would end or break the link are escaped.
fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());

    for c in path.chars() {
        match c {
            ' ' | '(' | ')' | '<' | '>' | '#' | '?' | '%' | '[' | ']' | '"' => {
                let mut buf = [0u8; 4];

                for b in c.encode_utf8(&mut buf).bytes() {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            c => out.push(c),
        }
    }

    out
}

/// The citations of `doc`'s source lines that the catalogue knows, as (start, end, Markdown
/// link) edits in source order. Each link is labelled `[1]`, `[2]`, … in that order, so a
/// hover stays short. Fenced code is skipped.
pub(crate) fn edits(doc: &str) -> Vec<(usize, usize, String)> {
    // Most comments cite nothing, and the first citation reads the whole catalogue.
    if !doc.contains("[@") {
        return Vec::new();
    }

    edits_in(doc, catalogue())
}

fn edits_in(doc: &str, catalogue: &Catalogue<'_>) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    let mut at = 0;

    for line in doc.split_inclusive('\n') {
        let start = at;
        let trimmed = line.trim_start();

        at += line.len();

        if let Some(open) = fence {
            if trimmed.starts_with(open) {
                fence = None;
            }

            continue;
        }

        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fence = Some(&trimmed[..3]);
            continue;
        }

        if !(trimmed.starts_with("Sources:") || trimmed.starts_with("Format sources:")) {
            continue;
        }

        let mut rest = 0;

        while let Some(open) = line[rest..].find("[@") {
            let open = rest + open;
            let Some(close) = line[open..].find(']').map(|n| open + n) else {
                break;
            };
            let inside = &line[open + 2..close];
            let (key, location) = match inside.split_once(',') {
                Some((key, location)) => (key.trim(), Some(location)),
                None => (inside.trim(), None),
            };

            if let Some(url) = catalogue.url(key, location) {
                out.push((
                    start + open,
                    start + close + 1,
                    format!("[[{}]](<{url}>)", out.len() + 1),
                ));
            }

            rest = close + 1;
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "# Code sources\n\n## tsoding/markut\n\nhttps://github.com/tsoding/markut\n\nCommit: abc123\n\n## someone/elsewhere\n\nhttps://codeberg.org/someone/elsewhere\n\nCommit: def456\n";
    const VIDEOS: &str = "## jblow-stream-2019-06-12-color-animation-editor\n\nColor animation editor\n\nhttps://www.youtube.com/watch?v=VIDEO\n\nDate: 2019-06-12\n";

    const SPECS: &str =
        "## spec-dwarfstd-dwarf5\n\nDWARF 5\n\nhttps://dwarfstd.org/dwarf5std.html\n";

    fn fixture() -> Catalogue<'static> {
        Catalogue::parse(&[
            (Kind::Code, CODE),
            (Kind::Video, VIDEOS),
            (Kind::Page, SPECS),
        ])
    }

    #[test]
    fn code_goes_to_the_line_at_the_catalogued_commit() {
        let c = fixture();

        assert_eq!(
            c.url("tsoding/markut", Some(" src/main.jai:40")).as_deref(),
            Some("https://github.com/tsoding/markut/blob/abc123/src/main.jai#L40")
        );
        assert_eq!(
            c.url("someone/elsewhere", Some("a b.jai:7")).as_deref(),
            Some("https://codeberg.org/someone/elsewhere/src/commit/def456/a%20b.jai#L7")
        );
    }

    #[test]
    fn a_video_starts_at_the_cited_time() {
        let c = fixture();
        let key = "jblow-stream-2019-06-12-color-animation-editor";

        assert_eq!(
            c.url(key, Some("1:02:03")).as_deref(),
            Some("https://www.youtube.com/watch?v=VIDEO&t=3723s")
        );
        assert_eq!(
            c.url(key, Some("5:07-6:00")).as_deref(),
            Some("https://www.youtube.com/watch?v=VIDEO&t=307s")
        );
    }

    #[test]
    fn a_spec_goes_to_its_page() {
        assert_eq!(
            fixture()
                .url("spec-dwarfstd-dwarf5", Some("DW_TAG_member"))
                .as_deref(),
            Some("https://dwarfstd.org/dwarf5std.html")
        );
    }

    #[test]
    fn only_known_keys_on_source_lines_become_links() {
        let doc = "See [@tsoding/markut, a.jai:1].\n\nSources: [@tsoding/markut, a.jai:1], [@unknown, 1:00]\n";
        let edits = edits_in(doc, &fixture());

        assert_eq!(edits.len(), 1);
        let (start, end, link) = &edits[0];

        assert_eq!(&doc[*start..*end], "[@tsoding/markut, a.jai:1]");
        assert_eq!(
            link,
            "[[1]](<https://github.com/tsoding/markut/blob/abc123/a.jai#L1>)"
        );
    }

    #[test]
    fn citations_are_numbered_in_order_across_source_lines() {
        let doc = "Sources: [@tsoding/markut, a.jai:1], [@someone/elsewhere, b.jai:2]\nFormat sources: [@spec-dwarfstd-dwarf5]\n";
        let labels: Vec<String> = edits_in(doc, &fixture())
            .into_iter()
            .map(|(_, _, link)| link[..=link.find("](").unwrap()].to_owned())
            .collect();

        assert_eq!(labels, ["[[1]]", "[[2]]", "[[3]]"]);
    }

    #[test]
    fn fenced_code_is_left_alone() {
        let doc = "```\nSources: [@tsoding/markut, a.jai:1]\n```\n";

        assert!(edits_in(doc, &fixture()).is_empty());
    }

    #[test]
    fn every_catalogued_source_has_a_url() {
        let c = catalogue();

        assert!(c.0.len() > 100);
        assert!(c.0.values().all(|e| e.url.starts_with("http")));
        assert!(
            c.0.values()
                .filter(|e| e.kind == Kind::Code)
                .all(|e| e.commit.is_some())
        );
    }
}
