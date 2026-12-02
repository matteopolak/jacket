//! `--coverage-format html`: one page with no outside files. A file tree on the left, with each
//! folder's and file's share of lines run; an overview of the modules and the files that miss the
//! most; and each file's source, coloured as Jai, with how often each line ran and, when the runs
//! told the tests apart, which tests ran it. See `mod.rs`.
//!
//! Each file's view is a `<template>` the page shows when its address (`#/path:line`) is opened,
//! so a large report does not lay out every file at once.
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use super::report::{Data, Function, Group, Tally, rows, total};
use crate::markup::escape;

const STYLE: &str = r#"
:root { color-scheme: light; --bg: #fff; --side: #f6f8fa; --fg: #1f2328; --muted: #59636e; --line: #d1d9e0; --hover: #eaeef2; --accent: #0969da;
  --hit: #dafbe1; --hit-edge: #1a7f37; --miss: #ffebe9; --miss-edge: #cf222e; --good: #1a7f37; --fair: #9a6700; --poor: #cf222e; --track: #eaeef2;
  --kw: #cf222e; --type: #953800; --str: #0a3069; --num: #0550ae; --fn: #8250df; --var: #1f2328; --field: #0550ae; --member: #0550ae; --module: #953800; --note: #0550ae; --comment: #59636e; }
@media (prefers-color-scheme: dark) { :root { color-scheme: dark; --bg: #0d1117; --side: #010409; --fg: #e6edf3; --muted: #9198a1; --line: #3d444d; --hover: #1c2128; --accent: #4493f8;
  --hit: #12261e; --hit-edge: #3fb950; --miss: #3c1618; --miss-edge: #f85149; --good: #3fb950; --fair: #d29922; --poor: #f85149; --track: #262c36;
  --kw: #ff7b72; --type: #ffa657; --str: #a5d6ff; --num: #79c0ff; --fn: #d2a8ff; --var: #e6edf3; --field: #79c0ff; --member: #79c0ff; --module: #ffa657; --note: #79c0ff; --comment: #9198a1; } }
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--fg); font: 14px/1.5 system-ui, sans-serif; display: grid; grid-template-columns: minmax(16rem, 22rem) 1fr; height: 100vh; }
a { color: var(--accent); text-decoration: none; } a:hover { text-decoration: underline; }
code, .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
aside { background: var(--side); border-right: 1px solid var(--line); display: flex; flex-direction: column; min-height: 0; }
aside header { padding: .8rem .8rem .5rem; border-bottom: 1px solid var(--line); }
aside h1 { margin: 0 0 .1rem; font-size: 1rem; } aside h1 a { color: inherit; }
aside .total { color: var(--muted); font-size: .85rem; }
aside input[type=search] { width: 100%; margin-top: .5rem; padding: .3rem .5rem; border: 1px solid var(--line); border-radius: 6px; background: var(--bg); color: var(--fg); font: inherit; }
aside label { display: block; margin-top: .4rem; font-size: .85rem; color: var(--muted); }
nav { overflow: auto; padding: .4rem 0 2rem; font-size: .88rem; }
nav ul { list-style: none; margin: 0; padding: 0 0 0 .9rem; } nav > ul { padding-left: .3rem; }
nav summary, nav li > a { display: flex; align-items: center; gap: .4rem; padding: .1rem .5rem; border-radius: 4px; color: var(--fg); cursor: pointer; white-space: nowrap; }
nav summary:hover, nav li > a:hover { background: var(--hover); text-decoration: none; }
nav li > a.on { background: var(--hover); font-weight: 600; }
nav .name { overflow: hidden; text-overflow: ellipsis; flex: 1; }
nav summary .name { font-weight: 500; }
.pct { font: 600 .75rem/1 ui-monospace, monospace; padding: .15rem .3rem; border-radius: 4px; min-width: 3.2rem; text-align: right; }
.good { color: var(--good); } .fair { color: var(--fair); } .poor { color: var(--poor); } .none { color: var(--muted); }
main { overflow: auto; min-width: 0; }
.page { padding: 1.2rem 1.5rem 4rem; max-width: 80rem; }
h2 { margin: 0 0 .2rem; font-size: 1.25rem; word-break: break-all; } h3 { margin: 1.6rem 0 .5rem; font-size: 1rem; }
.sub { color: var(--muted); margin: 0 0 1rem; }
.bar { display: inline-block; width: 6rem; height: .5rem; background: var(--track); border-radius: 3px; overflow: hidden; vertical-align: middle; margin-right: .4rem; }
.bar > span { display: block; height: 100%; }
.bar .good { background: var(--good); } .bar .fair { background: var(--fair); } .bar .poor { background: var(--poor); }
table.grid { border-collapse: collapse; width: 100%; font-size: .9rem; }
table.grid th, table.grid td { padding: .35rem .6rem; border-bottom: 1px solid var(--line); text-align: right; white-space: nowrap; }
table.grid th:first-child, table.grid td:first-child { text-align: left; white-space: normal; }
table.grid th { font-weight: 600; color: var(--muted); }
.stats { display: flex; flex-wrap: wrap; gap: .6rem 1.6rem; margin: .4rem 0 1rem; }
.stats div { color: var(--muted); } .stats b { color: var(--fg); font-weight: 600; }
.tools { position: sticky; top: 0; z-index: 2; display: flex; gap: .5rem; align-items: center; padding: .5rem 0; background: var(--bg); border-bottom: 1px solid var(--line); }
.tools button { white-space: nowrap; font: inherit; font-size: .85rem; padding: .2rem .6rem; border: 1px solid var(--line); border-radius: 6px; background: var(--side); color: var(--fg); cursor: pointer; }
.tools button:hover { background: var(--hover); } .tools button:disabled { opacity: .45; cursor: default; }
.tools .count { white-space: nowrap; color: var(--muted); font-size: .85rem; }
.tools .hint { color: var(--muted); font-size: .8rem; margin-left: auto; text-align: right; }
@media (max-width: 70rem) { .tools .hint { display: none; } }
.scroll { overflow-x: auto; }
.procs { columns: 18rem; column-gap: 1.5rem; margin: 0; padding: 0; list-style: none; font-size: .88rem; }
.procs li { break-inside: avoid; padding: .05rem 0; display: flex; gap: .5rem; }
.procs .n { margin-left: auto; color: var(--muted); font-variant-numeric: tabular-nums; }
.procs .unrun a { color: var(--poor); }
table.src { border-collapse: collapse; min-width: 100%; font: 12.5px/1.6 ui-monospace, SFMono-Regular, Menlo, monospace; margin-top: .5rem; }
table.src td { padding: 0; vertical-align: top; }
table.src td.ln { width: 1%; padding: 0 .8rem 0 .6rem; text-align: right; color: var(--muted); user-select: none; font-variant-numeric: tabular-nums; border-left: 3px solid transparent; }
table.src td.ln a { color: inherit; }
table.src td.ct { width: 1%; padding: 0 .7rem; text-align: right; color: var(--muted); user-select: none; font-variant-numeric: tabular-nums; white-space: nowrap; }
table.src td.code { white-space: pre; padding-right: 1rem; tab-size: 4; }
table.src tr.h td { background: var(--hit); } table.src tr.h td.ln { border-left-color: var(--hit-edge); }
table.src tr.m td { background: var(--miss); } table.src tr.m td.ln { border-left-color: var(--miss-edge); }
table.src tr.m td.ct { color: var(--miss-edge); font-weight: 600; }
table.src tr.h td.ct.by { cursor: pointer; text-decoration: underline dotted; }
table.src tr:target td, table.src tr.flash td { box-shadow: inset 0 1px var(--accent), inset 0 -1px var(--accent); }
.k, .d { color: var(--kw); } .t { color: var(--type); } .s { color: var(--str); } .n { color: var(--num); } .f { color: var(--fn); } .v { color: var(--var); }
.p { color: var(--field); } .e { color: var(--member); } .m { color: var(--module); } .a { color: var(--note); } .c { color: var(--comment); font-style: italic; }
#pop { position: fixed; z-index: 5; max-width: 28rem; max-height: 60vh; overflow: auto; background: var(--bg); border: 1px solid var(--line); border-radius: 8px; box-shadow: 0 8px 24px rgba(0,0,0,.2); padding: .6rem .8rem; font-size: .85rem; }
#pop[hidden] { display: none; } #pop h4 { margin: 0 0 .3rem; font-size: .85rem; } #pop ul { margin: 0; padding-left: 1.1rem; } #pop li { word-break: break-all; }
#pop .muted { color: var(--muted); }
@media (max-width: 52rem) { body { grid-template-columns: 1fr; height: auto; } aside { max-height: 45vh; border-right: 0; border-bottom: 1px solid var(--line); } }
"#;

const SCRIPT: &str = r#"
(() => {
  const files = JSON.parse(document.getElementById('files').textContent);
  const tests = JSON.parse(document.getElementById('tests').textContent);
  const byPath = new Map(files.map((f, i) => [f.path, i]));
  const main = document.querySelector('main');
  const overview = document.getElementById('overview');
  const pop = document.getElementById('pop');
  let misses = [], at = -1;

  function route() {
    pop.hidden = true;
    const hash = decodeURIComponent(location.hash.slice(1));
    const m = /^\/(.*?)(?::(\d+))?$/.exec(hash);
    const index = m ? byPath.get(m[1]) : undefined;
    document.querySelectorAll('nav a.on').forEach((a) => a.classList.remove('on'));
    if (index === undefined) {
      main.replaceChildren(overview.content.cloneNode(true));
      main.scrollTop = 0;
      document.title = 'Test coverage';
      return;
    }
    const link = document.querySelector('nav a[data-i="' + index + '"]');
    if (link) {
      link.classList.add('on');
      for (let d = link.closest('details'); d; d = d.parentElement.closest('details')) d.open = true;
      link.scrollIntoView({ block: 'nearest' });
    }
    if (main.dataset.file !== String(index)) {
      main.replaceChildren(document.getElementById('t' + index).content.cloneNode(true));
      main.dataset.file = String(index);
      // A missed block starts at a missed line after one that ran; lines with no count (blank
      // lines, comments) do not end a block.
      misses = [];
      let last = '';
      for (const row of main.querySelectorAll('table.src tr')) {
        if (!row.className) continue;
        if (row.className === 'm' && last !== 'm') misses.push(row);
        last = row.className;
      }
      document.title = files[index].path + ' — Test coverage';
    }
    at = -1;
    if (m[2]) jump(main.querySelector('#L' + m[2]));
    else main.scrollTop = 0;
    buttons();
  }

  function jump(row) {
    if (!row) return;
    row.scrollIntoView({ block: 'center' });
    row.classList.add('flash');
    setTimeout(() => row.classList.remove('flash'), 900);
  }

  function buttons() {
    const prev = main.querySelector('[data-go="-1"]'), next = main.querySelector('[data-go="1"]');
    if (!prev) return;
    prev.disabled = misses.length === 0;
    next.disabled = misses.length === 0;
    const count = main.querySelector('.count');
    if (count) count.textContent = misses.length === 0 ? 'Every line ran' : (at < 0 ? misses.length : (at + 1) + ' of ' + misses.length) + ' missed ' + (misses.length === 1 ? 'block' : 'blocks');
  }

  function go(step) {
    if (misses.length === 0) return;
    at = (at + step + misses.length) % misses.length;
    jump(misses[at]);
    buttons();
  }

  function showTests(cell) {
    const row = cell.closest('tr');
    const file = main.dataset.file;
    const by = document.getElementById('c' + file);
    const list = by ? (JSON.parse(by.textContent)[row.id.slice(1)] || []) : [];
    const shown = list.slice(0, 200).map((t) => '<li>' + escape(tests[t]) + '</li>').join('');
    pop.innerHTML = '<h4>Line ' + row.id.slice(1) + ' ran ' + cell.title + '</h4>' +
      (list.length ? '<div class="muted">by ' + list.length + (list.length === 1 ? ' test' : ' tests') + '</div><ul>' + shown + '</ul>' +
        (list.length > 200 ? '<div class="muted">and ' + (list.length - 200) + ' more</div>' : '') : '');
    const box = cell.getBoundingClientRect();
    pop.hidden = false;
    pop.style.left = Math.min(box.right + 6, innerWidth - pop.offsetWidth - 8) + 'px';
    pop.style.top = Math.min(box.top, innerHeight - pop.offsetHeight - 8) + 'px';
  }

  function escape(text) {
    return text.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
  }

  function filter() {
    const q = document.getElementById('q').value.toLowerCase();
    const missedOnly = document.getElementById('missed').checked;
    for (const a of document.querySelectorAll('nav li > a')) {
      const f = files[a.dataset.i];
      a.parentElement.hidden = (q && !f.path.toLowerCase().includes(q)) || (missedOnly && f.missed === 0);
    }
    for (const d of [...document.querySelectorAll('nav details')].reverse()) {
      const any = [...d.querySelectorAll('li > a')].some((a) => !a.parentElement.hidden);
      d.parentElement.hidden = !any;
      if (q || missedOnly) d.open = any;
    }
  }

  document.addEventListener('click', (event) => {
    const go_ = event.target.closest('[data-go]');
    if (go_) return go(Number(go_.dataset.go));
    const cell = event.target.closest('td.ct.by');
    if (cell) { event.stopPropagation(); return showTests(cell); }
    if (!pop.contains(event.target)) pop.hidden = true;
  });
  document.addEventListener('keydown', (event) => {
    if (event.target.matches('input')) {
      if (event.key === 'Escape') event.target.blur();
      return;
    }
    if (event.key === 'Escape') pop.hidden = true;
    else if (event.key === 'n' || event.key === ']') go(1);
    else if (event.key === 'p' || event.key === '[') go(-1);
    else if (event.key === '/') { event.preventDefault(); document.getElementById('q').focus(); }
  });
  document.getElementById('q').addEventListener('input', filter);
  document.getElementById('missed').addEventListener('change', filter);
  addEventListener('hashchange', route);
  route();
})();
"#;

/// The class that colours a share: most of it ran, some of it, or little.
fn grade(tally: Tally) -> &'static str {
    match tally.percent() {
        _ if tally.total == 0 => "none",
        p if p >= 90.0 => "good",
        p if p >= 70.0 => "fair",
        _ => "poor",
    }
}

fn percent(tally: Tally) -> String {
    if tally.total == 0 {
        "—".to_string()
    } else {
        format!("{:.1}%", tally.percent())
    }
}

fn bar(tally: Tally) -> String {
    format!(
        "<span class=\"bar\"><span class=\"{}\" style=\"width:{:.1}%\"></span></span>{}",
        grade(tally),
        tally.percent(),
        percent(tally)
    )
}

fn cells(tally: Tally) -> String {
    format!(
        "<td>{}/{}</td><td>{}</td>",
        tally.hit,
        tally.total,
        bar(tally)
    )
}

/// How often a line ran, short enough for a narrow column: `7`, `1.2k`, `35M`.
fn short_count(n: u64) -> String {
    let scaled = |n: u64, unit: u64, suffix: &str| {
        let value = n as f64 / unit as f64;

        if value < 10.0 {
            format!("{value:.1}{suffix}")
        } else {
            format!("{value:.0}{suffix}")
        }
    };

    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => scaled(n, 1_000, "k"),
        1_000_000..1_000_000_000 => scaled(n, 1_000_000, "M"),
        _ => scaled(n, 1_000_000_000, "G"),
    }
}

/// A reported file: where it is, what is shown for it, and its lines and procedures.
struct File<'a> {
    path: &'a Path,
    /// Shown from the base folder, with `/` between folders.
    name: String,
    lines: Tally,
    functions: Tally,
}

impl File<'_> {
    fn missed(&self) -> usize {
        self.lines.total - self.lines.hit
    }
}

fn tally_lines(counts: &BTreeMap<u32, u64>) -> Tally {
    Tally {
        hit: counts.values().filter(|n| **n > 0).count(),
        total: counts.len(),
    }
}

fn tally_functions(functions: &[Function]) -> Tally {
    Tally {
        hit: functions.iter().filter(|f| f.hits > 0).count(),
        total: functions.len(),
    }
}

/// A folder of the tree: the folders and files below it, by name.
#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    /// Indices into the files.
    files: Vec<(String, usize)>,
    lines: Tally,
}

impl Folder {
    fn add(&mut self, parts: &[&str], index: usize, lines: Tally) {
        self.lines.hit += lines.hit;
        self.lines.total += lines.total;

        match parts {
            [] => {}
            [name] => self.files.push(((*name).to_string(), index)),
            [folder, rest @ ..] => self
                .folders
                .entry((*folder).to_string())
                .or_default()
                .add(rest, index, lines),
        }
    }

    /// The folders and files as nested lists. A folder holding only one folder is shown as one
    /// entry (`store/record`), so a deep path does not take a level for each folder.
    fn render(&self, files: &[File], out: &mut String) {
        out.push_str("<ul>");

        for (name, folder) in &self.folders {
            let mut name = name.clone();
            let mut folder = folder;

            while folder.files.is_empty() && folder.folders.len() == 1 {
                let (inner, below) = folder.folders.iter().next().expect("one folder");

                name = format!("{name}/{inner}");
                folder = below;
            }

            let _ = write!(
                out,
                "<li><details open><summary><span class=\"name\">{}/</span><span class=\"pct {}\">{}</span></summary>",
                escape(&name),
                grade(folder.lines),
                percent(folder.lines)
            );

            folder.render(files, out);
            out.push_str("</details></li>");
        }

        for (name, index) in &self.files {
            let file = &files[*index];
            let _ = write!(
                out,
                "<li><a href=\"#/{}\" data-i=\"{index}\" title=\"{}: {}/{} lines\"><span class=\"name\">{}</span><span class=\"pct {}\">{}</span></a></li>",
                escape(&file.name),
                escape(&file.name),
                file.lines.hit,
                file.lines.total,
                escape(name),
                grade(file.lines),
                percent(file.lines)
            );
        }

        out.push_str("</ul>");
    }
}

/// One file's view: its numbers, its procedures and its source.
fn file_view(file: &File, index: usize, data: &Data) -> String {
    let counts = &data.lines[file.path];
    let functions = data.functions.get(file.path).map_or(&[][..], Vec::as_slice);
    let by = data.covered_by.get(file.path);
    let mut out = String::new();
    let _ = write!(
        out,
        "<div class=\"page\"><h2 class=\"mono\">{}</h2><div class=\"stats\"><div>Lines <b>{}/{}</b> {}</div><div>Procedures <b>{}/{}</b> {}</div><div>Missed lines <b>{}</b></div></div>",
        escape(&file.name),
        file.lines.hit,
        file.lines.total,
        bar(file.lines),
        file.functions.hit,
        file.functions.total,
        bar(file.functions),
        file.missed()
    );

    if !functions.is_empty() {
        let mut sorted: Vec<&Function> = functions.iter().collect();

        // Those never called first: they are what is missing.
        sorted.sort_by_key(|f| (f.hits > 0, f.line));
        out.push_str("<h3>Procedures</h3><ul class=\"procs\">");

        for function in sorted {
            let _ = write!(
                out,
                "<li class=\"{}\"><a class=\"mono\" href=\"#/{}:{}\">{}</a><span class=\"n\" title=\"calls\">{}</span></li>",
                if function.hits == 0 {
                    "unrun"
                } else {
                    ""
                },
                escape(&file.name),
                function.line,
                escape(&function.name),
                if function.hits == 0 {
                    "never called".to_string()
                } else {
                    format!("{}×", short_count(function.hits))
                }
            );
        }

        out.push_str("</ul>");
    }

    out.push_str("<h3>Source</h3><div class=\"tools\"><button data-go=\"-1\" title=\"Previous missed block (p)\">↑ Previous miss</button><button data-go=\"1\" title=\"Next missed block (n)\">↓ Next miss</button><span class=\"count\"></span><span class=\"hint\">n / p jump between misses · / searches files</span></div>");
    out.push_str("<div class=\"scroll\">");
    out.push_str(&source(file.path, counts, by.is_some()));
    out.push_str("</div>");
    out.push_str("</div>");

    if let Some(by) = by {
        let json: BTreeMap<String, &Vec<u32>> =
            by.iter().map(|(line, t)| (line.to_string(), t)).collect();
        let _ = write!(
            out,
            "<script type=\"application/json\" id=\"c{index}\">{}</script>",
            script_json(&json)
        );
    }

    out
}

/// A file's lines as table rows: number, how often it ran, and the code. A line the measurement
/// has no count for is plain. `by` says whether the page knows which tests ran each line.
fn source(file: &Path, counts: &BTreeMap<u32, u64>, by: bool) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let code = crate::doc::highlight_lines(&text);
    let mut out = String::from("<table class=\"src\">");
    let row = |out: &mut String, line: u32, code: &str| {
        let (class, count) = match counts.get(&line) {
            Some(0) => ("m", "<td class=\"ct\" title=\"never\">0</td>".to_string()),
            Some(n) => (
                "h",
                format!(
                    "<td class=\"ct{}\" title=\"{n} {}\">{}</td>",
                    if by {
                        " by"
                    } else {
                        ""
                    },
                    if *n == 1 {
                        "time"
                    } else {
                        "times"
                    },
                    short_count(*n)
                ),
            ),
            None => ("", "<td class=\"ct\"></td>".to_string()),
        };
        let _ = writeln!(
            out,
            "<tr id=\"L{line}\" class=\"{class}\"><td class=\"ln\">{line}</td>{count}<td class=\"code\">{code}</td></tr>"
        );
    };

    for (i, code) in code.iter().enumerate() {
        row(&mut out, i as u32 + 1, code);
    }

    // Lines past the end of a file that cannot be read (or has changed) are still listed.
    for line in counts.keys().filter(|l| **l as usize > code.len()) {
        row(&mut out, *line, "");
    }

    out.push_str("</table>");
    out
}

/// `value` as JSON that cannot end the `<script>` element holding it.
fn script_json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|_| "null".into())
        .replace("</", "<\\/")
}

/// The overview: the modules, then the files that miss the most lines.
fn overview(data: &Data, base: &Path, files: &[File]) -> String {
    let modules = rows(data, base, Group::Module);
    let (lines, functions) = total(&modules);
    let mut out = format!(
        "<div class=\"page\"><h2>Test coverage</h2><p class=\"sub\">{} of {} lines and {} of {} procedures ran, in {} files.</p><div class=\"stats\"><div>Lines {}</div><div>Procedures {}</div></div>",
        lines.hit,
        lines.total,
        functions.hit,
        functions.total,
        files.len(),
        bar(lines),
        bar(functions)
    );

    out.push_str("<h3>Modules</h3><table class=\"grid\"><tr><th>Module</th><th>Lines</th><th>Cover</th><th>Procedures</th><th>Cover</th></tr>");

    for module in &modules {
        let _ = write!(
            out,
            "<tr><td class=\"mono\">{}</td>{}{}</tr>",
            escape(&module.name),
            cells(module.lines),
            cells(module.functions)
        );
    }

    out.push_str("</table>");
    let mut worst: Vec<&File> = files.iter().filter(|f| f.missed() > 0).collect();

    worst.sort_by(|a, b| b.missed().cmp(&a.missed()).then(a.name.cmp(&b.name)));

    if !worst.is_empty() {
        out.push_str("<h3>Most missed lines</h3><table class=\"grid\"><tr><th>File</th><th>Missed</th><th>Lines</th><th>Cover</th></tr>");

        for file in worst.iter().take(25) {
            let _ = write!(
                out,
                "<tr><td><a class=\"mono\" href=\"#/{}\">{}</a></td><td>{}</td>{}</tr>",
                escape(&file.name),
                escape(&file.name),
                file.missed(),
                cells(file.lines)
            );
        }

        out.push_str("</table>");
    }

    out.push_str("</div>");
    out
}

/// The page for `data`, paths shown from `base`.
pub(super) fn render(data: &Data, base: &Path) -> String {
    let files: Vec<File> = data
        .lines
        .iter()
        .map(|(path, counts)| File {
            path,
            name: path
                .strip_prefix(base)
                .unwrap_or(path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
            lines: tally_lines(counts),
            functions: tally_functions(data.functions.get(path).map_or(&[][..], Vec::as_slice)),
        })
        .collect();
    let mut tree = Folder::default();

    for (index, file) in files.iter().enumerate() {
        let parts: Vec<&str> = file.name.split('/').collect();

        tree.add(&parts, index, file.lines);
    }

    let mut nav = String::new();

    tree.render(&files, &mut nav);
    let listing: Vec<serde_json::Value> = files
        .iter()
        .map(|f| serde_json::json!({ "path": f.name, "missed": f.missed() }))
        .collect();
    let mut page = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Test coverage</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<aside><header><h1><a href=\"#\">Test coverage</a></h1><div class=\"total\">{} lines</div><input id=\"q\" type=\"search\" placeholder=\"Find a file\" aria-label=\"Find a file\"><label><input id=\"missed\" type=\"checkbox\"> Only files with missed lines</label></header><nav aria-label=\"Files\">{nav}</nav></aside>\n<main></main>\n<div id=\"pop\" hidden></div>\n",
        bar(tally_total(&files)),
    );
    let _ = writeln!(
        page,
        "<template id=\"overview\">{}</template>",
        overview(data, base, &files)
    );

    for (index, file) in files.iter().enumerate() {
        let _ = writeln!(
            page,
            "<template id=\"t{index}\">{}</template>",
            file_view(file, index, data)
        );
    }

    let _ = write!(
        page,
        "<script type=\"application/json\" id=\"files\">{}</script>\n<script type=\"application/json\" id=\"tests\">{}</script>\n<script>{SCRIPT}</script>\n</body>\n</html>\n",
        script_json(&listing),
        script_json(&data.tests)
    );
    page
}

fn tally_total(files: &[File]) -> Tally {
    files.iter().fold(Tally::default(), |sum, f| Tally {
        hit: sum.hit + f.lines.hit,
        total: sum.total + f.lines.total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(
        files: &[(&str, &str, BTreeMap<u32, u64>)],
        edit: impl FnOnce(&mut Data, &Path),
    ) -> String {
        let dir = std::env::temp_dir().join(format!(
            "jacket-cov-html-{}-{}",
            std::process::id(),
            files.len()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut data = Data::default();

        for (name, text, counts) in files {
            let file = dir.join(name);

            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            data.lines.insert(file, counts.clone());
        }

        edit(&mut data, &dir);
        let page = render(&data, &dir);
        let _ = std::fs::remove_dir_all(&dir);

        page
    }

    #[test]
    fn the_page_is_self_contained_and_marks_lines_by_whether_they_ran() {
        let page = page(
            &[(
                "a.jai",
                "one :: () {}\nif a < b && c { }\n\nthree\n",
                [(1, 3), (2, 0), (4, 1), (9, 0)].into(),
            )],
            |_, _| {},
        );

        assert!(page.starts_with("<!doctype html>"), "{page}");

        for outside in ["http://", "https://", "src=", "<link", "<script src"] {
            assert!(!page.contains(outside), "{outside} in the page");
        }

        // Line 1 ran three times, and its code is coloured.
        assert!(page.contains("<tr id=\"L1\" class=\"h\"><td class=\"ln\">1</td><td class=\"ct\" title=\"3 times\">3</td><td class=\"code\"><span class=\"f\">one</span>"), "{page}");
        // Line 2 never ran; its code is escaped.
        assert!(page.contains("<tr id=\"L2\" class=\"m\"><td class=\"ln\">2</td><td class=\"ct\" title=\"never\">0</td>"), "{page}");
        assert!(
            page.contains("&lt;") && page.contains("&amp;&amp;"),
            "{page}"
        );
        // Line 3 has no count; line 9 is past the end of the file and still listed.
        assert!(
            page.contains("<tr id=\"L3\" class=\"\"><td class=\"ln\">3</td><td class=\"ct\"></td>"),
            "{page}"
        );
        assert!(
            page.contains("<tr id=\"L9\" class=\"m\"><td class=\"ln\">9</td>"),
            "{page}"
        );
        assert!(page.contains("title=\"a.jai: 2/4 lines\""), "{page}");
    }

    #[test]
    fn the_tree_nests_folders_and_joins_a_folder_that_holds_only_a_folder() {
        let page = page(
            &[
                ("src/deep/inner/a.jai", "a\n", [(1, 1)].into()),
                ("src/b.jai", "b\n", [(1, 0)].into()),
            ],
            |_, _| {},
        );

        assert!(
            page.contains("<span class=\"name\">src/</span><span class=\"pct poor\">50.0%</span>"),
            "{page}"
        );
        assert!(
            page.contains(
                "<span class=\"name\">deep/inner/</span><span class=\"pct good\">100.0%</span>"
            ),
            "{page}"
        );
        assert!(page.contains("href=\"#/src/deep/inner/a.jai\""), "{page}");
        // The file that misses the most is listed in the overview.
        assert!(page.contains("<h3>Most missed lines</h3>"), "{page}");
    }

    #[test]
    fn a_line_lists_the_tests_that_ran_it_when_they_are_known() {
        let page = page(
            &[("a.jai", "x\ny\n", [(1, 2), (2, 1)].into())],
            |data, dir| {
                data.tests = vec!["first".into(), "second </script>".into()];
                data.covered_by
                    .insert(dir.join("a.jai"), [(1, vec![0, 1]), (2, vec![1])].into());
            },
        );

        assert!(
            page.contains("<td class=\"ct by\" title=\"2 times\">2</td>"),
            "{page}"
        );
        assert!(page.contains("{\"1\":[0,1],\"2\":[1]}"), "{page}");
        assert!(
            page.contains("[\"first\",\"second <\\/script>\"]"),
            "{page}"
        );
    }

    #[test]
    fn counts_are_short() {
        assert_eq!(short_count(999), "999");
        assert_eq!(short_count(1_234), "1.2k");
        assert_eq!(short_count(35_000_000), "35M");
    }
}
