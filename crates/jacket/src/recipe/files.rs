//! A source that is a few files of a repository, each with its own hash, instead of an archive.
//!
//! ```toml
//! [versions]
//! "2026.10.6-6af574a1" = { commit = "…", url = "https://example.com/…/{file}", files = { "api/GL/glext.h" = "…" } }
//! ```
use std::collections::BTreeMap;
use std::path::{Component, Path};

use super::is_sha256;
use crate::net::Pinned;

/// The hash that stands for a source: `sha256`, that of its archive, or that of the list of its `files`, which names each
/// one's hash.
pub(super) fn pinned(files: &BTreeMap<String, String>, sha256: &str) -> Result<String, String> {
    if files.is_empty() {
        return if is_sha256(sha256) {
            Ok(sha256.to_string())
        } else {
            Err("`sha256` is not 64 hexadecimal digits".into())
        };
    }

    if !sha256.is_empty() {
        return Err("has both `sha256`, for an archive, and `files`".into());
    }

    let mut list = String::new();

    for (path, hash) in files {
        let inside = Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        let plain = path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._+-".contains(&b));

        if path.is_empty() || !inside || !plain {
            return Err(format!(
                "`files`: `{path}` is not a path in the source of letters, digits, `/`, `.`, `_`, `+` and `-`"
            ));
        }

        if !is_sha256(hash) {
            return Err(format!("`files.\"{path}\"` is not 64 hexadecimal digits"));
        }

        list.push_str(&format!("{hash}  {path}\n"));
    }

    Ok(crate::sha256::hex_of(list.as_bytes()))
}

/// The address of single files says where the path goes, and that of an archive has no path.
pub(super) fn check_url(files: &BTreeMap<String, String>, url: &str) -> Result<(), String> {
    match (files.is_empty(), url.contains("{file}")) {
        (false, false) => Err("has `files`, and its `url` has no `{file}`".into()),
        (true, true) => Err("has a `url` with `{file}`, and no `files`".into()),
        _ => Ok(()),
    }
}

/// Downloads each of `files` from `url` to its path in `folder`.
pub(super) fn download(
    files: &BTreeMap<String, String>,
    url: &str,
    folder: &Path,
) -> Result<(), String> {
    let files: Vec<_> = files
        .iter()
        .map(|(path, sha256)| Pinned {
            url: url.replace("{file}", path),
            sha256,
            dest: folder.join(path),
        })
        .collect();

    crate::net::download_all(&files, "jacket dep")
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use test_support::TempDir;

    use super::super::{Cache, Recipe, System};

    /// Answers each of `requests` requests with the path it asks for.
    fn echo(requests: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();

        std::thread::spawn(move || {
            for _ in 0..requests {
                let mut stream = listener.accept().unwrap().0;
                let mut request = [0; 4096];
                let length = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let path = request.split(' ').nth(1).unwrap();

                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{path}",
                    path.len()
                )
                .unwrap();
            }
        });

        format!("http://{address}")
    }

    fn hash(text: &str) -> String {
        crate::sha256::hex_of(text.as_bytes())
    }

    fn recipe(source: &str, version: &str) -> Result<Recipe, String> {
        let text = format!(
            "module = \"Small\"\n[source]\ntag = \"v{{version}}\"\nlicense = [\"a.h\"]\n{source}\n\
             [bindings]\nheaders = [\"a.h\"]\nlibrary = \"libsmall\"\n[build]\nunits = [\"a.c\"]\n\
             [versions]\n\"1.0.0\" = {{ {version} }}\n"
        );

        Recipe::parse("small", &text, &[])
    }

    #[test]
    fn a_source_of_files_is_each_of_them_at_its_path() {
        let dir = TempDir::new("recipe-files");
        let cache = Cache::new(dir.path().join("cache"));
        let files = format!(
            "files = {{ \"a.h\" = \"{}\", \"api/GL/b.h\" = \"{}\" }}",
            hash("/v1.0.0/a.h"),
            hash("/v1.0.0/api/GL/b.h"),
        );
        let source = format!("url = \"{}/{{tag}}/{{file}}\"", echo(2));
        let recipe = recipe(&source, &files).unwrap();
        let resolved = recipe.resolve("1.0.0", System::host()).unwrap();
        let fetched = cache.fetch(&resolved, None).unwrap();
        let read = |path: &str| std::fs::read_to_string(fetched.tree.join(path)).unwrap();

        assert_eq!(read("a.h"), "/v1.0.0/a.h");
        assert_eq!(read("api/GL/b.h"), "/v1.0.0/api/GL/b.h");

        // A short name, since a Windows path may have 260 characters.
        assert_eq!(fetched.tree.file_name().unwrap().len(), 24);
        assert!(
            fetched
                .sha256
                .starts_with(fetched.tree.file_name().unwrap().to_str().unwrap())
        );

        // The server is gone, and the project records one hash.
        assert_eq!(
            cache.fetched(&resolved, Some(&fetched.sha256)).unwrap(),
            fetched
        );
        assert!(recipe.has_only_tested());

        let error = cache
            .fetch(&recipe.resolve("1.0.1", System::host()).unwrap(), None)
            .unwrap_err();

        assert!(
            error.contains("it takes only the versions it lists"),
            "{error}"
        );
    }

    #[test]
    fn a_file_with_another_hash_leaves_no_source() {
        let dir = TempDir::new("recipe-files-hash");
        let cache = Cache::new(dir.path().join("cache"));
        let files = format!(
            "files = {{ \"a.h\" = \"{}\", \"b.h\" = \"{}\" }}",
            hash("/a.h"),
            hash("something else"),
        );
        let recipe = recipe(&format!("url = \"{}/{{file}}\"", echo(2)), &files).unwrap();
        let resolved = recipe.resolve("1.0.0", System::host()).unwrap();

        let error = cache.fetch(&resolved, None).unwrap_err();

        assert!(
            error.starts_with("could not fetch the source of small 1.0.0 from http://127.0.0.1:"),
            "{error}"
        );
        assert!(error.contains("/b.h has the sha256 "), "{error}");
        assert!(cache.fetched(&resolved, None).is_err());
    }

    #[test]
    fn a_mistake_in_a_list_of_files_is_an_error_naming_it() {
        let good = "0".repeat(64);
        let url = "url = \"https://example.com/{file}\"";

        for (source, version, expected) in [
            (
                url,
                format!("files = {{ \"a.h\" = \"{good}\" }}, sha256 = \"{good}\""),
                "both `sha256`",
            ),
            (
                url,
                "files = { \"a.h\" = \"12\" }".into(),
                "`files.\"a.h\"` is not 64",
            ),
            (
                url,
                format!("files = {{ \"../a.h\" = \"{good}\" }}"),
                "`../a.h` is not a path in the source",
            ),
            (
                url,
                format!("files = {{ \"a b.h\" = \"{good}\" }}"),
                "`a b.h` is not a path in the source",
            ),
            (
                "url = \"https://example.com/a.h\"",
                format!("files = {{ \"a.h\" = \"{good}\" }}"),
                "its `url` has no `{file}`",
            ),
            (
                "root = \"small\"\nurl = \"https://example.com/{file}\"",
                format!("sha256 = \"{good}\""),
                "no `files`",
            ),
        ] {
            let error = recipe(source, &version).unwrap_err();

            assert!(error.contains(expected), "{error}");
        }
    }
}
