//! Paths as messages show them.

use std::path::Path;

/// `path` as a message shows it, as `jaic` shows paths: relative to `base` when it is inside it or
/// up to two folders above it (`.` for `base` itself), else as given, with `/` between folders on
/// every OS.
///
/// ```ignore
/// assert_eq!(path(Path::new("/p/target/a.json"), Path::new("/p")), "target/a.json");
/// assert_eq!(path(Path::new("/p/target/a"), Path::new("/p/x/y")), "../../target/a");
/// ```
pub(crate) fn path(path: &Path, base: &Path) -> String {
    let canonical = jaic::canonicalize(base).ok();
    let bases = [canonical.as_deref(), Some(base)];
    let below = bases
        .into_iter()
        .flatten()
        .find_map(|base| path.strip_prefix(base).ok());
    let shown = match below {
        Some(below) if below.as_os_str().is_empty() => ".".to_string(),
        Some(below) => below.to_string_lossy().into_owned(),
        None => bases
            .into_iter()
            .flatten()
            .map(|base| jaic::display_path_from(base, path))
            .find(|shown| Path::new(shown) != path)
            .unwrap_or_else(|| path.to_string_lossy().into_owned()),
    };

    shown.replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_below_the_base_are_relative() {
        assert_eq!(
            path(Path::new("/p/target/a.json"), Path::new("/p")),
            "target/a.json"
        );
        assert_eq!(path(Path::new("/p"), Path::new("/p")), ".");
        assert_eq!(path(Path::new("/q/a"), Path::new("/p")), "/q/a");
    }

    #[test]
    fn paths_up_to_two_folders_above_the_base_are_relative() {
        assert_eq!(
            path(Path::new("/p/target/a"), Path::new("/p/x/y")),
            "../../target/a"
        );
        assert_eq!(path(Path::new("/p/a"), Path::new("/p/x/y/z")), "/p/a");
    }
}
