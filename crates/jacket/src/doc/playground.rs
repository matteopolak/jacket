//! The playground page of the generated site, and the browser-compiler bundle it runs on.
use std::path::Path;

use super::site::Site;
use super::view::{Content, NavCategory, PageHead, PageView, Sidebar};

/// The playground page's file.
pub(super) const PATH: &str = "playground.html";

/// What a playground needs of a bundle, as `tools/browser/build_scripting_wasm.py` stages it.
const REQUIRED: [&str; 5] = [
    "jai_wasm.wasm",
    "engine.mjs",
    "jaifmt-playground.jai",
    "examples.json",
    // The licences of the Rust code in the module: a site hands out both.
    "THIRD_PARTY_RUST.txt",
];

/// How to get a bundle, for the page and for the error.
pub(super) const BUILD_HINT: &str = "python3 tools/browser/build_scripting_wasm.py --release --output target/doc-runtime\njacket doc --runtime target/doc-runtime";

/// The files of `dir`, a bundle, as `(path below runtime/, bytes)`: the five it must have and
/// every file `examples.json` lists.
pub(super) fn bundle(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let read = |name: &str| {
        std::fs::read(dir.join(name)).map_err(|e| {
            format!(
                "the playground bundle: cannot read {} ({})",
                dir.join(name).display(),
                jaic::io_reason(&e)
            )
        })
    };
    let mut files = Vec::new();

    for name in REQUIRED {
        files.push((name.to_owned(), read(name)?));
    }

    let index = std::str::from_utf8(&files[3].1)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .ok_or_else(|| {
            format!(
                "the playground bundle: {} is not valid JSON",
                dir.join("examples.json").display()
            )
        })?;
    let listed = |entry: &serde_json::Value, key: &str| -> Vec<String> {
        entry[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    };

    for entry in index["examples"].as_array().into_iter().flatten() {
        let name = entry["name"].as_str().unwrap_or_default();

        for file in listed(entry, "files")
            .into_iter()
            .chain(listed(entry, "assets"))
        {
            let path = format!("{name}/{file}");

            if !safe(&path) {
                return Err(format!(
                    "the playground bundle: examples.json lists an unsafe path `{path}`"
                ));
            }

            let bytes = read(&path)?;

            files.push((path, bytes));
        }
    }

    Ok(files)
}

/// A relative path that stays inside the folder it is joined to.
fn safe(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The library's `modules/` files below `runtime/` as one JSON map, which the page supplies to
/// the compiler beside every program so it can import them.
pub(crate) fn library_modules(root: &Path) -> Result<(String, Vec<u8>), String> {
    let files = super::example_check::module_files(root)?;

    Ok((
        MODULES.into(),
        serde_json::to_vec(&files).map_err(|e| e.to_string())?,
    ))
}

/// The files of the `runtime` bundle, if any, and with `library` its modules (see
/// [`library_modules`]).
pub(crate) fn site_bundle(
    runtime: Option<&Path>,
    library: Option<&Path>,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut files = runtime
        .map(bundle)
        .transpose()
        .map_err(|e| {
            format!(
                "{e}\nhelp: build one with\n  {}",
                BUILD_HINT.replace('\n', "\n  ")
            )
        })?
        .unwrap_or_default();

    if let Some(root) = library {
        files.push(library_modules(root)?);
    }

    Ok(files)
}

/// The file `library_modules` makes, below `runtime/`.
pub(crate) const MODULES: &str = "modules.json";

/// `runtime.json`: where the page finds the files of the bundle, and with `modules` the library's
/// own modules.
pub(crate) fn runtime_json(modules: bool) -> String {
    let mut spec = serde_json::json!({
        "engine": "runtime/engine.mjs",
        "wasm": "runtime/jai_wasm.wasm",
        "formatter": "runtime/jaifmt-playground.jai",
        "examples": "runtime/examples.json",
    });

    if modules {
        spec["modules"] = format!("runtime/{MODULES}").into();
    }

    spec.to_string() + "\n"
}

/// The playground page, with the module list beside it.
pub(super) fn page(site: &Site, nav: &[NavCategory]) -> PageView {
    let href = site.page_href(PATH);
    let mut nav = nav.to_vec();

    for link in nav
        .iter_mut()
        .flat_map(|c| c.groups.iter_mut())
        .flat_map(|g| g.links.iter_mut())
    {
        link.current = link.href == href;
    }

    PageView {
        head: PageHead::default(),
        not_found: false,
        title: site.title("Playground"),
        description: format!("Write, run and share {} code in the browser.", site.name),
        path: PATH.into(),
        side_label: "Modules".into(),
        sidebar: Sidebar::Modules {
            categories: nav,
        },
        outline: Vec::new(),
        content: Content::Playground {
            ready: site.runtime,
            hint: "jacket doc".into(),
            runtime_url: site.href("runtime.json"),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use test_support::TempDir;

    use super::*;

    fn staged(extra: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new("doc-playground");

        for name in REQUIRED {
            fs::write(dir.path().join(name), "{\"examples\":[]}").unwrap();
        }

        for (name, text) in extra {
            let path = dir.path().join(name);

            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        dir
    }

    #[test]
    fn a_bundle_is_the_required_files_and_the_listed_examples() {
        let dir = staged(&[
            (
                "examples.json",
                r#"{"examples":[{"name":"hello","files":["main.jai"],"assets":["assets/a.png"]}]}"#,
            ),
            ("hello/main.jai", "main :: () {}"),
            ("hello/assets/a.png", "png"),
        ]);
        let names: Vec<_> = bundle(dir.path())
            .unwrap()
            .into_iter()
            .map(|f| f.0)
            .collect();

        assert_eq!(
            names,
            [
                "jai_wasm.wasm",
                "engine.mjs",
                "jaifmt-playground.jai",
                "examples.json",
                "THIRD_PARTY_RUST.txt",
                "hello/main.jai",
                "hello/assets/a.png"
            ]
        );
    }

    #[test]
    fn a_missing_file_in_a_given_bundle_says_how_to_build_one() {
        let dir = staged(&[]);

        fs::remove_file(dir.path().join("engine.mjs")).unwrap();
        let error = site_bundle(Some(dir.path()), None).unwrap_err();

        assert!(error.contains("engine.mjs"), "{error}");
        assert!(error.contains("build_scripting_wasm.py"), "{error}");
    }

    #[test]
    fn an_example_cannot_name_a_file_outside_the_bundle() {
        let dir = staged(&[(
            "examples.json",
            r#"{"examples":[{"name":"x","files":["../secret"],"assets":[]}]}"#,
        )]);

        assert!(bundle(dir.path()).unwrap_err().contains("unsafe"));
    }
}
