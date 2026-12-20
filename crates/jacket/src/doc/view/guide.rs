//! Extra Markdown pages: `[[doc.page]]` files under one sidebar heading, `[[doc.section]]`
//! files split into an overview and one page per `###` heading, each its own sidebar heading,
//! and a `[doc.book]`: a contents page and its chapters, with a sidebar of their own and editor
//! blocks.
use std::path::Path;

use jacket_config::schema::Doc;
use jaic::fxhash::HashMap;

use super::super::example_check::{Program, Ran};
use super::super::markdown::{self, Segment, Settings};
use super::super::semantic::Checked;
use super::super::site::Site;
use super::super::{console, example, highlight};
use super::{
    Content, DocSegment, GroupPart, Link, NavCategory, NavGroup, NavLink, Outline, PageHead,
    PageView, Sidebar,
};
use crate::markup::escape;

/// `from` (a path in `docs/`) joined with the relative `link`, normalised.
fn repo_path(from: &str, link: &str) -> String {
    let mut parts: Vec<&str> = from.split('/').collect();

    parts.pop();

    for part in link.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }

    parts.join("/")
}

/// One page to write.
struct Page {
    name: String,
    md: String,
    /// The file it came from, from the repository root, for resolving its links.
    repo: String,
    /// Where it is written: `tools/command-line.html`.
    path: String,
    /// The sidebar heading it is under.
    heading: String,
    /// The coloured HTML of its `console` blocks, by their text.
    consoles: Consoles,
    /// A page of the book: its sidebar is the book's, and its Jai blocks are editors.
    book: bool,
    /// The program files its `program=NAME` fences show parts of, by `NAME`.
    programs: Programs,
}

type Consoles = HashMap<String, String>;

type Programs = HashMap<String, String>;

/// The program files the editor fences of `md` (the file `file` in `dir`) show parts of, by the
/// name a fence gives (`program=calc/1.jai`, from the page's folder).
fn read_programs(dir: &Path, file: &str, md: &str, book: bool) -> Result<Programs, String> {
    let folder = dir.join(file);
    let folder = folder.parent().unwrap_or(dir);
    let mut out = Programs::default();

    for (line, info, code) in fences(md) {
        let Some(name) = example::program_name(&info).filter(|_| is_jai(&info)) else {
            continue;
        };

        if !out.contains_key(name) {
            let path = folder.join(name);
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("{file}:{line}: cannot read {}: {e}", path.display()))?;

            out.insert(name.to_owned(), text);
        }

        // A block that is not an editor shows lines of the file all the same, and they must
        // still be there.
        if !example::is_editor(&info, book) {
            example::locate(&out[name], &code)
                .map_err(|e| format!("{file}:{line}: a block of program={name}: {e}"))?;
        }
    }

    Ok(out)
}

/// The program a fence of `page` shows part of, and where: `None` for a fence that is its whole
/// program, an error when the fence's lines are not one place of the program it names.
fn part<'a>(
    page: &'a Page,
    (line, info, code): (usize, &str, &str),
) -> Result<Option<example::Part<'a>>, String> {
    let Some(name) = example::program_name(info) else {
        return Ok(None);
    };
    let program = page
        .programs
        .get(name)
        .ok_or_else(|| format!("{}:{line}: program={name} was not read", page.repo))?;
    let first = example::locate(program, code)
        .map_err(|e| format!("{}:{line}: a block of program={name}: {e}", page.repo))?;

    Ok(Some(example::Part {
        program,
        first,
    }))
}

/// The path of the `[doc] home` page among the guides, until it takes the front page's place.
pub(crate) const HOME: &str = "index.html";

/// Every extra page and the sidebar headings that list them.
pub(crate) struct Guides {
    pages: Vec<Page>,
    pub nav: Vec<NavCategory>,
    /// A whole file's page.
    files: HashMap<String, String>,
    /// A heading of a split file: the page it became, or the overview's anchor.
    anchors: HashMap<(String, String), String>,
    /// The book's sidebar, shown on its pages only.
    book_nav: Vec<NavCategory>,
    /// The book's header link: its name and the contents page.
    pub book_link: Option<(String, String)>,
    /// The book's pages in reading order, for the previous and next links: the contents page,
    /// then the chapters as its sidebar lists them. Each is its written path and its link.
    book_order: Vec<(String, Link)>,
}

/// The pages before and after the one written at `path` in `order`, if it is there.
fn neighbours(order: &[(String, Link)], path: &str) -> (Option<Link>, Option<Link>) {
    let Some(at) = order.iter().position(|(p, _)| p == path) else {
        return (None, None);
    };

    (
        at.checked_sub(1).map(|i| order[i].1.clone()),
        order.get(at + 1).map(|(_, l)| l.clone()),
    )
}

/// The book's heading and folder when `[doc.book]` names none.
const BOOK_NAME: &str = "Learn";

/// The chapters a book's contents file lists, in order, under the `##` heading they follow:
/// `(part, label, file)`, `file` relative to the contents file. A chapter is the first link to a
/// local `.md` file on a list line.
pub(crate) fn chapters(contents: &str) -> Vec<(String, String, String)> {
    let mut part = String::new();
    let mut out = Vec::new();
    let mut in_code = false;

    for line in contents.lines() {
        if fence(line) {
            in_code = !in_code;
        }

        if in_code {
            continue;
        }

        if let Some(heading) = line.strip_prefix("## ") {
            heading.trim().clone_into(&mut part);
            continue;
        }

        let item = line.trim_start();
        let listed = item.starts_with(['-', '*', '+'])
            || item
                .split_once(". ")
                .is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));

        if !listed {
            continue;
        }

        let mut rest = item;

        while let Some(open) = rest.find('[') {
            let after = &rest[open + 1..];
            let Some((label, tail)) = after.split_once("](") else {
                break;
            };
            let Some((target, next)) = tail.split_once(')') else {
                break;
            };
            let file = target.split('#').next().unwrap_or("");

            if file.ends_with(".md") && !file.contains("://") && !file.starts_with('/') {
                out.push((part.clone(), label.replace('`', ""), file.to_owned()));
                break;
            }

            rest = next;
        }
    }

    out
}

/// The book's files, contents first, relative to the config folder.
pub(crate) fn book_files(dir: &Path, doc: &Doc) -> Result<Vec<String>, String> {
    let Some(book) = &doc.book else {
        return Ok(Vec::new());
    };
    let (md, _) = read(dir, &book.file)?;
    let mut files = vec![book.file.clone()];

    for (_, _, file) in chapters(&md) {
        files.push(repo_path(&book.file, &file));
    }

    Ok(files)
}

/// A `##` group of a split file.
struct Group {
    name: String,
    prose: String,
    entries: Vec<(String, String)>,
}

fn fence(line: &str) -> bool {
    line.trim_start().starts_with("```")
}

/// The text before the first `##`, and the groups after it. `###` before any `##` starts a group
/// with no name.
fn split(md: &str) -> (String, Vec<Group>) {
    let mut intro = String::new();
    let mut groups: Vec<Group> = Vec::new();
    let mut in_code = false;

    for line in md.lines() {
        if fence(line) {
            in_code = !in_code;
        }

        let heading = if in_code {
            None
        } else {
            line.strip_prefix("## ").map(|h| (2, h))
        }
        .or_else(|| {
            if in_code {
                None
            } else {
                line.strip_prefix("### ").map(|h| (3, h))
            }
        });

        match heading {
            Some((2, name)) => groups.push(Group {
                name: name.trim().into(),
                prose: String::new(),
                entries: Vec::new(),
            }),
            Some((_, name)) => {
                if groups.is_empty() {
                    groups.push(Group {
                        name: String::new(),
                        prose: String::new(),
                        entries: Vec::new(),
                    });
                }

                let g = groups.last_mut().unwrap();

                g.entries.push((name.trim().into(), String::new()));
            }
            None => {
                let to = match groups.last_mut() {
                    None => &mut intro,
                    Some(g) => match g.entries.last_mut() {
                        Some((_, body)) => body,
                        None => &mut g.prose,
                    },
                };

                to.push_str(line);
                to.push('\n');
            }
        }
    }

    (intro, groups)
}

/// The first paragraph of `md`, on one line.
fn first_paragraph(md: &str) -> String {
    let mut out = Vec::new();

    for line in md.lines() {
        let t = line.trim();

        if t.is_empty() {
            if out.is_empty() {
                continue;
            }

            break;
        }

        if t.starts_with(['#', '|', '`', '-', '>']) && out.is_empty() {
            continue;
        }

        out.push(t);
    }

    out.join(" ")
}

fn link(href: &str, label: &str) -> NavLink {
    NavLink {
        href: href.into(),
        label: label.into(),
        title: None,
        depth: 0,
        current: false,
        experimental: false,
        generated: false,
    }
}

/// A page's markdown, and the colours its `console` blocks were captured in.
fn read(dir: &Path, file: &str) -> Result<(String, Consoles), String> {
    let path = dir.join(file);
    let md = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let consoles = console::rendered(&path, &md);

    Ok((md, consoles))
}

/// A `###` entry's body as a page of its own: `####` headings become `##`, `#####` become `###`.
fn promote(body: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;

    for line in body.lines() {
        if fence(line) {
            in_code = !in_code;
        }

        let line = match line.strip_prefix("##") {
            Some(rest) if !in_code && (rest.starts_with("## ") || rest.starts_with("### ")) => rest,
            _ => line,
        };

        out.push_str(line);
        out.push('\n');
    }

    out
}

/// Reads every page and works out the sidebar headings. `prefix` is the config folder's path in
/// the repository.
pub(crate) fn collect(site: &Site, dir: &Path, prefix: &str, doc: &Doc) -> Result<Guides, String> {
    let (home, pages, sections) = (doc.home.as_deref(), &doc.page[..], &doc.section[..]);
    let mut out = Guides {
        pages: Vec::new(),
        nav: Vec::new(),
        files: HashMap::default(),
        anchors: HashMap::default(),
        book_nav: Vec::new(),
        book_link: None,
        book_order: Vec::new(),
    };

    if let Some(file) = home {
        let repo = repo_path(&format!("{prefix}x"), file);

        out.files.insert(repo.clone(), site.href(""));
        let (md, consoles) = read(dir, file)?;

        out.pages.push(Page {
            name: site.name.clone(),
            md,
            repo,
            path: HOME.into(),
            heading: String::new(),
            consoles,
            book: false,
            programs: Programs::default(),
        });
    }

    if !pages.is_empty() {
        let mut links = Vec::new();

        for page in pages {
            let stem = Path::new(&page.file)
                .file_stem()
                .map_or_else(|| page.name.clone(), |s| s.to_string_lossy().into_owned());
            let folder = format!("{}/{}", site.pages_dir(), markdown::slug(&stem));
            let repo = repo_path(&format!("{prefix}x"), &page.file);

            out.files.insert(repo.clone(), site.href(&folder));
            links.push(link(&site.href(&folder), &page.name));
            let (md, consoles) = read(dir, &page.file)?;

            out.pages.push(Page {
                name: page.name.clone(),
                md,
                repo,
                path: format!("{folder}.html"),
                heading: site.pages_title.clone(),
                consoles,
                book: false,
                programs: Programs::default(),
            });
        }

        out.nav.push(NavCategory {
            label: site.pages_title.clone(),
            groups: vec![NavGroup {
                label: String::new(),
                key: format!("{}/", site.pages_title),
                open: true,
                links,
            }],
        });
    }

    for section in sections {
        let (md, consoles) = read(dir, &section.file)?;
        let repo = repo_path(&format!("{prefix}x"), &section.file);
        let folder = markdown::slug(&section.name);
        let (intro, groups) = split(&md);
        let overview = site.href(&folder);

        out.files.insert(repo.clone(), overview.clone());
        let mut nav = NavCategory {
            label: section.name.clone(),
            groups: vec![NavGroup {
                label: String::new(),
                key: format!("{}/", section.name),
                open: true,
                links: vec![link(&overview, "Overview")],
            }],
        };
        // The overview: the intro, then each group's text and a list of its pages.
        let mut summary = intro;

        for g in &groups {
            if !g.name.is_empty() {
                let id = markdown::slug(&g.name);

                out.anchors
                    .insert((repo.clone(), id.clone()), format!("{overview}#{id}"));
                summary.push_str(&format!("## {}\n", g.name));
            }

            summary.push_str(&g.prose);
            summary.push('\n');
            let mut links = Vec::new();

            for (name, body) in &g.entries {
                let id = markdown::slug(name);
                let page = format!("{folder}/{id}");

                out.anchors
                    .insert((repo.clone(), id.clone()), site.href(&page));
                let lead = first_paragraph(body);

                summary.push_str(&format!("- [{name}](#{id})"));

                if !lead.is_empty() {
                    summary.push_str(&format!(": {lead}"));
                }

                summary.push('\n');
                links.push(link(&site.href(&page), name));
                out.pages.push(Page {
                    name: name.clone(),
                    md: format!("# {name}\n\n{}", promote(body)),
                    repo: repo.clone(),
                    path: format!("{page}.html"),
                    heading: section.name.clone(),
                    consoles: consoles.clone(),
                    book: false,
                    programs: Programs::default(),
                });
            }

            summary.push('\n');

            if !links.is_empty() {
                nav.groups.push(NavGroup {
                    label: g.name.clone(),
                    key: format!("{}/{}", section.name, g.name),
                    open: false,
                    links,
                });
            }
        }

        out.pages.push(Page {
            name: section.name.clone(),
            md: summary,
            repo,
            path: format!("{folder}.html"),
            heading: section.name.clone(),
            consoles,
            book: false,
            programs: Programs::default(),
        });
        out.nav.push(nav);
    }

    if let Some(book) = &doc.book {
        collect_book(site, dir, prefix, book, &mut out)?;
    }

    Ok(out)
}

/// The book's contents page at `<name as a slug>`, and its chapters below that folder, with a
/// sidebar of one group per part.
fn collect_book(
    site: &Site,
    dir: &Path,
    prefix: &str,
    book: &jacket_config::schema::DocBook,
    out: &mut Guides,
) -> Result<(), String> {
    let name = book.name.clone().unwrap_or_else(|| BOOK_NAME.into());
    let folder = markdown::slug(&name);
    let (md, consoles) = read(dir, &book.file)?;
    let repo = repo_path(&format!("{prefix}x"), &book.file);
    let contents = site.href(&folder);

    out.files.insert(repo.clone(), contents.clone());
    out.book_link = Some((name.clone(), contents.clone()));
    out.book_order.push((
        format!("{folder}.html"),
        Link {
            href: contents.clone(),
            label: "Contents".into(),
        },
    ));
    let mut groups = vec![NavGroup {
        label: String::new(),
        key: format!("{name}/"),
        open: true,
        links: vec![link(&contents, "Contents")],
    }];

    for (part, label, file) in chapters(&md) {
        let chapter_file = repo_path(&book.file, &file);
        let stem = Path::new(&file)
            .file_stem()
            .map_or_else(|| label.clone(), |s| s.to_string_lossy().into_owned());
        let page = format!("{folder}/{}", markdown::slug(&stem));
        let chapter_repo = repo_path(&format!("{prefix}x"), &chapter_file);

        if out.files.contains_key(&chapter_repo) {
            return Err(format!(
                "[doc.book] {}: {file} is listed twice, or is also a [[doc.page]] or [[doc.section]]",
                book.file
            ));
        }

        out.files.insert(chapter_repo.clone(), site.href(&page));
        out.book_order.push((
            format!("{page}.html"),
            Link {
                href: site.href(&page),
                label: label.clone(),
            },
        ));

        if groups.last().is_none_or(|g| g.label != part) {
            groups.push(NavGroup {
                label: part.clone(),
                key: format!("{name}/{part}"),
                open: true,
                links: Vec::new(),
            });
        }

        groups
            .last_mut()
            .expect("a group was pushed")
            .links
            .push(link(&site.href(&page), &label));
        let (chapter_md, chapter_consoles) = read(dir, &chapter_file)?;
        let programs = read_programs(dir, &chapter_file, &chapter_md, true)?;

        out.pages.push(Page {
            name: label,
            md: chapter_md,
            repo: chapter_repo,
            path: format!("{page}.html"),
            heading: name.clone(),
            consoles: chapter_consoles,
            book: true,
            programs,
        });
    }

    out.pages.push(Page {
        name: name.clone(),
        md,
        repo,
        path: format!("{folder}.html"),
        heading: name.clone(),
        consoles,
        book: true,
        programs: Programs::default(),
    });
    out.book_nav.push(NavCategory {
        label: name,
        groups,
    });
    Ok(())
}

/// The ```` ```jai ```` fences of `md` that are editors, with the line each opens on.
fn editor_fences(md: &str, book: bool) -> Vec<(usize, String, String)> {
    fences(md)
        .into_iter()
        .filter(|(_, info, _)| example::is_editor(info, book) && !is_grouped(info))
        .collect()
}

/// Whether a fence's language is Jai.
fn is_jai(info: &str) -> bool {
    info.split([' ', ',']).next() == Some("jai")
}

/// Every fence of `md`: the line it opens on, its words and its text.
fn fences(md: &str) -> Vec<(usize, String, String)> {
    let mut out = Vec::new();
    let mut open: Option<(usize, String)> = None;
    let mut code = String::new();

    for (n, line) in md.lines().enumerate() {
        let trimmed = line.trim_start();

        match &open {
            None => {
                if let Some(info) = trimmed.strip_prefix("```") {
                    open = Some((n + 1, info.trim().to_owned()));
                    code.clear();
                }
            }
            Some((at, info)) => {
                if trimmed.trim_end() == "```" {
                    out.push((*at, info.clone(), std::mem::take(&mut code)));

                    open = None;
                } else {
                    code.push_str(line);
                    code.push('\n');
                }
            }
        }
    }

    out
}

/// The name a block of `program=NAME` shows above its code: the path under the examples folder,
/// without the folder of the chapter (`../examples/build-programs/calc/build.jai` is
/// `calc/build.jai`).
fn file_caption(name: &str) -> String {
    let under = name.rsplit_once("examples/").map_or(name, |(_, rest)| rest);

    under
        .split_once('/')
        .map_or(under, |(_, rest)| rest)
        .to_owned()
}

/// A Jai block of `page` that names its file in a first line comment (`// calc/build.jai`) and
/// not in `program=`, which would check the block against that file.
fn file_labels(page: &Page) -> Vec<String> {
    static LABEL: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| {
        regex_lite::Regex::new(r"^// [A-Za-z0-9_./-]+\.(?:jai|toml)\s*$").expect("valid pattern")
    });

    fences(&page.md)
        .into_iter()
        .filter(|(_, info, code)| {
            is_jai(info)
                && !is_grouped(info)
                && example::program_name(info).is_none()
                && code.lines().next().is_some_and(|first| LABEL.is_match(first))
        })
        .map(|(line, _, code)| {
            format!(
                "{}:{line}: the block starts with the label `{}`; show lines of the file with `program=PATH` instead, so the page checks them against it",
                page.repo,
                code.lines().next().unwrap_or_default()
            )
        })
        .collect()
}

/// A fence that belongs to an example group or a before-and-after pair, which stay as they are.
fn is_grouped(info: &str) -> bool {
    matches!(
        info.split_whitespace().nth(1),
        Some("example" | "fixed" | "before" | "after")
    )
}

/// `nav` with the link to `href` marked, and its group open.
fn marked(nav: &[NavCategory], href: &str) -> Vec<NavCategory> {
    let mut nav = nav.to_vec();

    for g in nav.iter_mut().flat_map(|c| c.groups.iter_mut()) {
        for l in &mut g.links {
            if l.href == href {
                l.current = true;
                g.open = true;
            }
        }
    }

    nav
}

/// The `## ` and `### ` headings of a page, for its outline.
fn outline(md: &str) -> Vec<Outline> {
    let mut out = Vec::new();
    let mut in_code = false;

    for line in md.lines() {
        if fence(line) {
            in_code = !in_code;
            continue;
        }

        if in_code {
            continue;
        }

        let (sub, text) = if let Some(t) = line.strip_prefix("## ") {
            (false, t)
        } else if let Some(t) = line.strip_prefix("### ") {
            (true, t)
        } else {
            continue;
        };
        let label = text.trim().replace('`', "");

        out.push(Outline::Heading {
            id: markdown::slug(text),
            label,
            sub,
        });
    }

    out
}

/// A fence's code, coloured when it is Jai. A `console` block takes its colours from what its
/// commands printed (`consoles`), and is plain text without a capture. A Jai block's names take
/// the classes the type checker gave them when `site` checked it (`semantic::Checked::fragment`).
fn code_html(info: &str, code: &str, consoles: &Consoles, site: Option<&Site>) -> String {
    let lang = info.split([' ', ',']).next().unwrap_or("");

    if lang == "console" {
        return consoles
            .get(code)
            .cloned()
            .unwrap_or_else(|| escape(code.trim_end()));
    }

    let code = code.trim_end();

    let html = if lang == "jai" {
        let known = site.and_then(|s| s.known(&Checked::fragment(code), code));

        highlight::jai(code, &|_| None, known.as_ref())
    } else if lang == "diagnostic" {
        highlight::diagnostic(code)
    } else {
        highlight::other(lang, code).unwrap_or_else(|| escape(code))
    };

    example::numbered(lang, html)
}

/// A `jai example` fence and the fences after it that say what came of it, one group: a
/// `diagnostic` fence is the finding, a `jai fixed` fence the corrected code. Returns the group
/// and how many segments it took, starting at `at`.
fn group(
    segs: &[Segment],
    at: usize,
    consoles: &Consoles,
    site: Option<&Site>,
) -> (DocSegment, usize) {
    let mut parts = Vec::new();
    let mut used = 0;

    while let Some(Segment::Code {
        info,
        code,
    }) = segs.get(at + used)
    {
        let words: Vec<&str> = info.split_whitespace().collect();
        let label = match (words.first(), words.get(1)) {
            (_, Some(&"example")) if used == 0 => "Example",
            (Some(&"diagnostic"), _) if used > 0 => "Diagnostic",
            (_, Some(&"fixed")) if used > 0 => "Fixed",
            _ => break,
        };

        parts.push(GroupPart {
            label: label.to_owned(),
            code_html: code_html(info, code, consoles, site),
        });
        used += 1;
    }

    (
        DocSegment::Group {
            parts,
        },
        used,
    )
}

/// What a page's editor blocks need: the site, the page, and what each block's program printed
/// when the site was built, by its text.
struct Editors<'a> {
    site: &'a Site,
    page: &'a Page,
    ran: &'a HashMap<String, Ran>,
    /// The editor fences of the page in order, and how many were used.
    fences: Vec<(usize, String, String)>,
    next: std::cell::Cell<usize>,
}

impl Editors<'_> {
    /// The editor view of the next editor fence, when `info` and `code` are it.
    fn view(&self, info: &str, code: &str) -> Option<super::Example> {
        if !example::is_editor(info, self.page.book) || is_grouped(info) {
            return None;
        }

        let at = self.next.get();
        let (line, ..) = self
            .fences
            .get(at)
            .filter(|(_, i, c)| i.trim() == info.trim() && c.trim_end() == code.trim_end())?;

        self.next.set(at + 1);
        let block = example::page_block(info, code, (&self.page.repo, *line));
        // A fence whose lines are not in its program was reported by `programs`.
        let part = part(self.page, (*line, info, code)).ok().flatten();
        let text = part.map_or(block.code.as_str(), |p| p.program);

        Some(example::page_view(
            self.site,
            &block,
            self.ran.get(text),
            part,
        ))
    }
}

/// `jai before` and `jai after` fences next to each other become one side-by-side block. Words
/// after `after` (`indent-width=2`) are the settings the after side was formatted with. Editor
/// fences become examples with buttons and an output pane.
fn segments(segs: &[Segment], consoles: &Consoles, editors: Option<&Editors>) -> Vec<DocSegment> {
    let site = editors.map(|e| e.site);
    let mut out = Vec::new();
    let mut i = 0;

    while i < segs.len() {
        match &segs[i] {
            Segment::Html(h) => out.push(DocSegment::Html {
                prose_html: h.clone(),
            }),
            Segment::Code {
                info,
                code,
            } => {
                let words: Vec<&str> = info.split_whitespace().collect();
                let next = segs.get(i + 1).and_then(|s| match s {
                    Segment::Code {
                        info,
                        code,
                    } => Some((info, code)),
                    Segment::Html(_) => None,
                });

                match (words.get(1), next) {
                    (Some(&"example"), _) => {
                        let (group, used) = group(segs, i, consoles, site);

                        out.push(group);
                        i += used - 1;
                    }
                    (Some(&"before"), Some((after_info, after)))
                        if after_info.split_whitespace().nth(1) == Some("after") =>
                    {
                        let settings: Vec<&str> = after_info.split_whitespace().skip(2).collect();

                        out.push(DocSegment::Compare {
                            before_html: code_html(info, code, consoles, site),
                            after_html: code_html(after_info, after, consoles, site),
                            settings: settings.join(" ").replace('=', " = "),
                        });
                        i += 1;
                    }
                    _ => match editors.and_then(|e| e.view(info, code)) {
                        Some(example) => out.push(DocSegment::Example {
                            example,
                        }),
                        None => out.push(DocSegment::Code {
                            code_html: code_html(info, code, consoles, site),
                            console: info.split([' ', ',']).next() == Some("console"),
                            file: example::program_name(info)
                                .filter(|_| is_jai(info))
                                .map(file_caption),
                        }),
                    },
                }
            }
        }

        i += 1;
    }

    out
}

impl Guides {
    /// The page to link a header button to: the first `[[doc.page]]`, else the overview of the
    /// section named like `pages-title`. The home page is under no heading, so it is never one.
    pub(crate) fn first_href(&self, site: &Site) -> Option<String> {
        let overview = format!("{}.html", site.pages_dir());
        let guides = || self.pages.iter().filter(|p| p.path != HOME);

        guides()
            .find(|p| p.heading == site.pages_title && p.path != overview)
            .or_else(|| guides().find(|p| p.path == overview))
            .map(|p| site.page_href(&p.path))
    }

    /// The programs of every page's editor blocks, each once, to run while the site is built; an
    /// `Err` is a block that cannot be run as written. Blocks showing parts of one program run it
    /// once.
    pub(crate) fn programs(&self) -> Vec<Result<Program, String>> {
        let mut out = Vec::new();
        let mut seen = jaic::fxhash::HashSet::default();

        for page in &self.pages {
            out.extend(file_labels(page).into_iter().map(Err));

            for (line, info, code) in editor_fences(&page.md, page.book) {
                let block = example::page_block(&info, &code, (&page.repo, line));
                let program = match part(page, (line, &info, &code)) {
                    Ok(part) => example::page_program(&block, part),
                    Err(problem) => Some(Err(problem)),
                };

                match program {
                    Some(Ok(p)) if !seen.insert(p.text.clone()) => {}
                    Some(p) => out.push(p),
                    None => {}
                }
            }
        }

        out
    }

    /// The programs the type checker reads for the Jai blocks of every page: each editor block's
    /// whole program, unless the language server already named its names when it ran (`ran`),
    /// and every other Jai block as a fragment (`semantic::Checked::fragment`).
    pub(crate) fn checked_programs(&self, ran: &HashMap<String, Ran>) -> Vec<String> {
        let mut out = Vec::new();

        for page in &self.pages {
            let segs = markdown::segments(
                &page.md,
                &Settings {
                    heading_shift: 0,
                    heading_ids: false,
                    link: &|_| None,
                },
            );

            for seg in segs {
                let Segment::Code {
                    info,
                    code,
                } = seg
                else {
                    continue;
                };

                if info.split([' ', ',']).next() != Some("jai") {
                    continue;
                }

                if example::is_editor(&info, page.book) && !is_grouped(&info) {
                    continue;
                }

                out.push(Checked::fragment(code.trim_end()).text);
            }

            for (line, info, code) in editor_fences(&page.md, page.book) {
                let block = example::page_block(&info, &code, (&page.repo, line));
                let part = part(page, (line, &info, &code)).ok().flatten();
                let ran = ran.get(part.map_or(block.code.as_str(), |p| p.program));

                if ran.is_none_or(|r| r.roles.is_empty()) {
                    // The text `example::page_view` shows.
                    out.push(part.map_or(block.code.trim_end(), |p| p.program).to_owned());
                }
            }
        }

        out
    }

    /// The pages, each with the output its editor blocks printed (`ran`, by program text).
    pub(crate) fn pages(
        &self,
        site: &Site,
        nav: &[NavCategory],
        ran: &HashMap<String, Ran>,
    ) -> Vec<PageView> {
        self.pages
            .iter()
            .map(|page| {
                let href = site.page_href(&page.path);
                let here = &page.repo;
                let resolve = |dest: &str| -> Option<String> {
                    if dest.contains("://") || dest.starts_with('/') {
                        return Some(dest.to_owned());
                    }

                    let (target, anchor) = dest.split_once('#').unwrap_or((dest, ""));
                    let target = if target.is_empty() {
                        here.clone()
                    } else {
                        repo_path(here, target)
                    };

                    if let Some(to) = self.anchors.get(&(target.clone(), anchor.to_owned())) {
                        return Some(if *to == href {
                            format!("#{anchor}")
                        } else {
                            to.clone()
                        });
                    }

                    let anchor = if anchor.is_empty() {
                        String::new()
                    } else {
                        format!("#{anchor}")
                    };

                    if target == *here {
                        return Some(anchor);
                    }

                    if let Some(to) = self.files.get(&target) {
                        return Some(format!("{to}{anchor}"));
                    }

                    // A module's folder or its `module.jai` opens its API page.
                    let module = site.modules.iter().find(|m| {
                        let file = format!("{}{}", site.source_prefix, m.file);

                        file == target
                            || file
                                .rsplit_once('/')
                                .is_some_and(|(dir, _)| dir == target.trim_end_matches('/'))
                    });

                    if let Some(m) = module {
                        return Some(format!("{}{anchor}", site.module_href(&m.id)));
                    }

                    let at = if site.source_ref.is_empty() {
                        site.commit.as_deref()?
                    } else {
                        site.source_ref.as_str()
                    };

                    if site.repo.is_empty() {
                        return None;
                    }

                    Some(format!("{}/blob/{at}/{target}{anchor}", site.repo))
                };
                let segs = markdown::segments(
                    &page.md,
                    &Settings {
                        heading_shift: 0,
                        heading_ids: true,
                        link: &resolve,
                    },
                );
                let description = segs
                    .iter()
                    .find_map(|s| match s {
                        Segment::Html(h) if h.starts_with("<p>") => {
                            Some(markdown::plain(h).trim().to_owned())
                        }
                        _ => None,
                    })
                    .unwrap_or_default();

                let editors = Editors {
                    site,
                    page,
                    ran,
                    fences: editor_fences(&page.md, page.book),
                    next: std::cell::Cell::new(0),
                };
                let (prev, next) = if page.book {
                    neighbours(&self.book_order, &page.path)
                } else {
                    (None, None)
                };
                let side = if page.book {
                    &self.book_nav[..]
                } else {
                    nav
                };

                PageView {
                    head: PageHead::default(),
                    not_found: false,
                    title: site.title(&page.name),
                    description,
                    path: page.path.clone(),
                    side_label: page.heading.clone(),
                    sidebar: Sidebar::Modules {
                        categories: marked(side, &href),
                    },
                    outline: outline(&page.md),
                    content: Content::Guide {
                        segments: segments(&segs, &page.consoles, Some(&editors)),
                        prev,
                        next,
                    },
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DocSegment, Link, Page, Programs, Segment, chapters, editor_fences, file_caption,
        file_labels, neighbours, promote, read_programs, repo_path, segments, split,
    };

    #[test]
    fn book_pages_link_to_the_pages_beside_them() {
        let order: Vec<(String, Link)> = ["Contents", "One", "Two"]
            .iter()
            .enumerate()
            .map(|(n, label)| {
                (
                    format!("learn/{n}.html"),
                    Link {
                        href: format!("/learn/{n}"),
                        label: (*label).into(),
                    },
                )
            })
            .collect();
        let at = |n: usize| {
            let (prev, next) = neighbours(&order, &format!("learn/{n}.html"));

            (prev.map(|l| l.label), next.map(|l| l.label))
        };

        // The first page has nothing before it and the last nothing after.
        assert_eq!(at(0), (None, Some("One".into())));
        assert_eq!(at(1), (Some("Contents".into()), Some("Two".into())));
        assert_eq!(at(2), (Some("One".into()), None));
        assert_eq!(neighbours(&order, "other.html").0.map(|l| l.label), None);
    }

    #[test]
    fn a_book_lists_the_chapters_its_contents_link_under_each_part() {
        let found = chapters(
            "# Book\n\nSee [the reference](../ref.md).\n\n## Basics\n\n1. [Hello](hello.md): first.\n2. [`Types`](types.md#top) and [more](x.md)\n\n```\n- [no](code.md)\n```\n\n## Later\n\n- [Web](https://e.com/a.md), [Build](build.md)\n",
        );
        let found: Vec<(&str, &str, &str)> = found
            .iter()
            .map(|(p, l, f)| (p.as_str(), l.as_str(), f.as_str()))
            .collect();

        assert_eq!(
            found,
            [
                ("Basics", "Hello", "hello.md"),
                ("Basics", "Types", "types.md"),
                ("Later", "Build", "build.md"),
            ]
        );
    }

    #[test]
    fn book_blocks_are_editors_unless_they_say_fragment() {
        let md = "```jai\nmain :: () {}\n```\n\n```jai fragment\nx := 1;\n```\n\n```jai example\ny\n```\n\n```sh\nls\n```\n";
        let found: Vec<usize> = editor_fences(md, true).iter().map(|(l, ..)| *l).collect();

        assert_eq!(found, [1]);
        assert!(editor_fences(md, false).is_empty());
        let opted = editor_fences("```jai editor\nmain :: () {}\n```\n", false);

        assert_eq!(opted.len(), 1);
        assert_eq!(opted[0].2, "main :: () {}\n");
    }

    fn page(md: &str) -> Page {
        Page {
            name: "p".into(),
            md: md.into(),
            repo: "page.md".into(),
            path: "p.html".into(),
            heading: String::new(),
            consoles: super::Consoles::default(),
            book: true,
            programs: Programs::default(),
        }
    }

    #[test]
    fn a_first_line_naming_a_file_is_an_error_that_asks_for_program() {
        let found = file_labels(&page(
            "```jai fragment\n// calc/build.jai\nx := 1;\n```\n\n```jai fragment program=a.jai\n// calc/b.jai\n```\n\n```jai fragment\n// a note about a.jai\nx := 1;\n```\n",
        ));

        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("page.md:1: "), "{found:?}");
        assert!(found[0].contains("program=PATH"), "{found:?}");
    }

    #[test]
    fn a_fragment_that_shows_lines_of_a_file_must_find_them_there() {
        let dir = test_support::TempDir::new("guide-fragments");

        std::fs::write(dir.join("build.jai"), "a :: 1;\nb :: 2;\nc :: 3;\n").unwrap();
        let ok = "```jai fragment program=build.jai\nb :: 2;\nc :: 3;\n```\n";
        let programs = read_programs(&dir, "guide.md", ok, true).unwrap();

        assert_eq!(programs["build.jai"], "a :: 1;\nb :: 2;\nc :: 3;\n");

        let drifted = "```jai fragment program=build.jai\nb :: 20;\n```\n";
        let err = read_programs(&dir, "guide.md", drifted, true).unwrap_err();

        assert!(
            err.contains(
                "guide.md:1: a block of program=build.jai: its lines are not in the program"
            ),
            "{err}"
        );
    }

    #[test]
    fn a_files_caption_is_its_path_under_the_examples_folder_without_the_chapter() {
        assert_eq!(
            file_caption("../examples/build-programs/calc/build.jai"),
            "calc/build.jai"
        );
        assert_eq!(file_caption("calculator/memory.jai"), "memory.jai");
    }

    fn code(info: &str) -> Segment {
        Segment::Code {
            info: info.into(),
            code: "x\n".into(),
        }
    }

    #[test]
    fn an_example_and_what_follows_from_it_are_one_group() {
        let segs = [
            code("jai example"),
            code("diagnostic"),
            code("jai fixed"),
            code("jai"),
        ];
        let out = segments(&segs, &super::Consoles::default(), None);

        assert_eq!(out.len(), 2);
        let DocSegment::Group {
            parts,
        } = &out[0]
        else {
            panic!("the first three fences are a group");
        };
        let labels: Vec<_> = parts.iter().map(|p| p.label.as_str()).collect();

        assert_eq!(labels, ["Example", "Diagnostic", "Fixed"]);
        assert!(matches!(out[1], DocSegment::Code { .. }));
        // Without an example before it, a diagnostic is a plain block.
        assert!(matches!(
            segments(&[code("diagnostic")], &super::Consoles::default(), None)[0],
            DocSegment::Code { .. }
        ));
    }

    #[test]
    fn repo_links_resolve_from_the_page() {
        assert_eq!(
            repo_path("docs/reference/lint-rules.md", "../tools/jailint.md"),
            "docs/tools/jailint.md"
        );
        assert_eq!(
            repo_path("docs/reference/a.md", "b.md"),
            "docs/reference/b.md"
        );
    }

    #[test]
    fn sections_split_at_their_headings() {
        let (intro, groups) = split(
            "# T\n\nIntro.\n\n## A\n\nAbout A.\n\n### one\n\nOne.\n\n```\n### not\n```\n\n### two\n\nTwo.\n",
        );

        assert_eq!(intro, "# T\n\nIntro.\n\n");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "A");
        assert_eq!(groups[0].prose, "\nAbout A.\n\n");
        let names: Vec<_> = groups[0].entries.iter().map(|(n, _)| n.as_str()).collect();

        assert_eq!(names, ["one", "two"]);
        assert!(groups[0].entries[0].1.contains("### not"));
    }

    #[test]
    fn entry_headings_move_up_two_levels() {
        assert_eq!(
            promote("#### Options\n##### Deep\n```\n#### kept\n```\n## Kept\n"),
            "## Options\n### Deep\n```\n#### kept\n```\n## Kept\n"
        );
    }
}
