//! OSC 8 links on the file names of diagnostics.
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Layout, Style};

static LINKS: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The setting `with_hyperlinks` made for this thread, over the process-wide one.
    static SCOPED_LINKS: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Make every later diagnostic link each file name to the file (OSC 8). A tool turns this on
/// once, from [`hyperlinks_with`].
pub fn set_hyperlinks(on: bool) {
    LINKS.store(on, Ordering::Relaxed);
}

/// Run `f` with links on or off for this thread only, whatever the process-wide setting is.
pub fn with_hyperlinks<T>(on: bool, f: impl FnOnce() -> T) -> T {
    let before = SCOPED_LINKS.with(|scoped| scoped.replace(Some(on)));
    let result = f();

    SCOPED_LINKS.with(|scoped| scoped.set(before));
    result
}

pub(super) fn on() -> bool {
    SCOPED_LINKS
        .with(Cell::get)
        .unwrap_or_else(|| LINKS.load(Ordering::Relaxed))
}

/// Whether diagnostics in `style` link file names: on a `terminal` that gets coloured block
/// diagnostics and is not the bare Linux console, which prints the control sequence's text.
/// With no colour (`NO_COLOR`, a pipe, `--color never`) the output stays plain text.
///
/// ```
/// use jaic_syntax::render::{Layout, Style, hyperlinks_with};
/// let style = Style {
///     layout: Layout::Unicode,
///     color: true,
/// };
/// assert!(hyperlinks_with(style, true, |_| None));
/// assert!(!hyperlinks_with(style, false, |_| None));
/// ```
pub fn hyperlinks_with(style: Style, terminal: bool, env: impl Fn(&str) -> Option<String>) -> bool {
    terminal
        && style.color
        && matches!(style.layout, Layout::Ascii | Layout::Unicode)
        && env("TERM").as_deref() != Some("linux")
}

/// The `file://` address of `path`, made absolute and percent-encoded. Terminals take no line
/// or column in it.
///
/// ```
/// use std::path::Path;
/// let url = jaic_syntax::render::file_url(Path::new("/work/my app/a.jai"));
/// assert!(url.starts_with("file:///") && url.ends_with("/my%20app/a.jai"));
/// ```
pub fn file_url(path: &std::path::Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let text = absolute.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");

    if !text.starts_with('/') {
        url.push('/');
    }

    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                url.push(char::from(byte));
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }

    url
}

/// `text` as an OSC 8 link to `url`.
///
/// ```
/// assert_eq!(
///     jaic_syntax::render::hyperlink("file:///a.jai", "a.jai"),
///     "\x1b]8;;file:///a.jai\x1b\\a.jai\x1b]8;;\x1b\\"
/// );
/// ```
pub fn hyperlink(url: &str, text: &str) -> String {
    format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")
}
