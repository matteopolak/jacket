//! These tests share the integration suite's gate: jaic must be built beside jacket.
mod doc {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use test_support::{TempDir, toolchain};

    static RUN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn tools() -> Option<(PathBuf, PathBuf)> {
        let jacket = PathBuf::from(env!("CARGO_BIN_EXE_jacket"));
        let jaic = toolchain::paired_jaic(&jacket);

        Some((jacket, jaic))
    }

    fn repo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn theme_markup_tests_run_in_jai() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((jacket, _)) = tools() else {
            return;
        };
        let output = Command::new(jacket)
            .args(["test", "-j", "2", "--path"])
            .arg(repo().join("crates/jacket/src/doc/site"))
            .env("JAIC_STDLIB", repo().join("stdlib"))
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn tiny_library_writes_pages_and_checks_fragment_links() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((jacket, _)) = tools() else {
            return;
        };
        let temp = TempDir::new("doc-theme-e2e");

        temp.write("jacket.toml", "[doc]\npath = 'lib'\nname = 'Tiny'\n");
        temp.write(
            "lib/Tiny/module.jai",
            "// Tiny module.\n//\n// See [answer].\n\n// The answer.\nanswer :: 42;\n",
        );
        let run = |extra: &[&str]| {
            Command::new(&jacket)
                .arg("doc")
                .arg("--no-playground")
                .args(extra)
                .arg("--out")
                .arg(temp.join("site"))
                .env("JAIC_STDLIB", repo().join("stdlib"))
                .env("XDG_CACHE_HOME", temp.join("cache"))
                .env("LOCALAPPDATA", temp.join("cache"))
                .current_dir(&temp)
                .output()
                .unwrap()
        };
        let output = run(&["--emit-input", "input"]);

        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let input_file = temp.join("input/site.json");
        let mut bad_input: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&input_file).unwrap()).unwrap();

        bad_input["format"] = 999.into();
        std::fs::write(&input_file, serde_json::to_vec(&bad_input).unwrap()).unwrap();
        let cache = std::fs::read_dir(temp.join("cache/jacket/doc-site"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let native = cache.join(format!("doc-site{}", std::env::consts::EXE_SUFFIX));

        assert!(native.is_file(), "the theme is always compiled natively");
        let bad = Command::new(native)
            .env("JAIC_STDLIB", repo().join("stdlib"))
            .arg(temp.join("input"))
            .arg(temp.join("unused"))
            .arg("--check")
            .output()
            .unwrap();

        assert_eq!(bad.status.code(), Some(2));
        assert!(!temp.join("unused").exists());
        assert!(temp.join("site/.jacket-doc").is_file());
        assert!(temp.join("site/search-index.json").is_file());
        assert!(
            std::fs::read_to_string(temp.join("site/index.html"))
                .unwrap()
                .contains("Tiny")
        );
        let module = std::fs::read_to_string(temp.join("site/api/Tiny.html")).unwrap();

        assert!(module.contains("href=\"/api/Tiny/answer\""));
        let item = std::fs::read_to_string(temp.join("site/api/Tiny/answer.html")).unwrap();

        assert!(item.contains("The answer."));
        let icons = std::fs::read(temp.join("site/assets/icons.svg")).unwrap();
        let stamp = icons.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        }) >> 32;

        for icon in ["search", "system"] {
            assert!(item.contains(&format!("href=\"/assets/icons.svg?v={stamp:08x}#{icon}\"")));
        }

        assert!(!item.contains("assets/icons.svg#"));
        assert!(run(&["--check"]).status.success());
        temp.write("theme/assets/site.css", "body{color:green}");
        temp.write("theme/assets/extra.txt", "extra");
        temp.write(
            "jacket.toml",
            "[doc]\npath = 'lib'\nname = 'Tiny'\ntheme = 'theme'\n",
        );
        assert!(run(&[]).status.success());
        assert_eq!(
            std::fs::read_to_string(temp.join("site/assets/site.css")).unwrap(),
            "body{color:green}\n"
        );
        assert_eq!(
            std::fs::read_to_string(temp.join("site/assets/extra.txt")).unwrap(),
            "extra"
        );
        let overridden = std::fs::read_to_string(temp.join("site/index.html")).unwrap();
        let original_css = item
            .split("assets/site.css?v=")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();

        assert!(!overridden.contains(&format!("assets/site.css?v={original_css}")));
        temp.write("flag-theme/assets/site.css", "body{color:blue}");
        assert!(run(&["--theme", "flag-theme"]).status.success());
        assert_eq!(
            std::fs::read_to_string(temp.join("site/assets/site.css")).unwrap(),
            "body{color:blue}\n"
        );
        temp.write("bad-theme/parts.jai", "this is not valid Jai");
        let compile_error = run(&["--theme", "bad-theme"]);

        assert_eq!(compile_error.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&compile_error.stderr).contains("parts.jai"));
        // A link in trusted prose must be checked by the Jai writer as well.
        temp.write("broken.md", "# Guide\n\n[Missing](/missing)\n");
        temp.write(
            "jacket.toml",
            "[doc]\npath = 'lib'\n[[doc.page]]\nfile = 'broken.md'\nname = 'Broken'\n",
        );
        let broken = run(&["--check"]);

        assert_eq!(broken.status.code(), Some(1));
        let message = format!(
            "{}{}",
            String::from_utf8_lossy(&broken.stdout),
            String::from_utf8_lossy(&broken.stderr)
        );

        assert!(
            message.contains("/missing` leads to no written file"),
            "{message}"
        );

        // `--check` runs the editor blocks, so one that does not compile fails it.
        temp.write(
            "broken.md",
            "# Guide\n\n```jai editor\nmain :: () { x := y; }\n```\n",
        );
        let block = run(&["--check"]);

        assert_eq!(block.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&block.stderr).contains("1 of 1 editor blocks failed"));
    }

    #[test]
    fn the_tab_icon_follows_the_logo_unless_set_apart() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((jacket, _)) = tools() else {
            return;
        };
        let temp = TempDir::new("doc-icon");

        temp.write(
            "lib/Tiny/module.jai",
            "// Tiny.\n\n// The answer.\nanswer :: 42;\n",
        );
        temp.write("logo.svg", "<svg xmlns='http://www.w3.org/2000/svg'/>");
        temp.write("icon.png", "png");
        let index = |config: &str| {
            temp.write("jacket.toml", config);
            let output = Command::new(&jacket)
                .args(["doc", "--no-playground", "--out"])
                .arg(temp.join("site"))
                .env("JAIC_STDLIB", repo().join("stdlib"))
                .env("XDG_CACHE_HOME", temp.join("cache"))
                .env("LOCALAPPDATA", temp.join("cache"))
                .current_dir(&temp)
                .output()
                .unwrap();

            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            std::fs::read_to_string(temp.join("site/index.html")).unwrap()
        };
        let html = index("[doc]\npath = 'lib'\nlogo = 'logo.svg'\n");

        assert!(
            html.contains("<link rel=\"icon\" href=\"/assets/logo.svg\" type=\"image/svg+xml\">"),
            "{html}"
        );
        let html = index("[doc]\npath = 'lib'\nlogo = 'logo.svg'\nicon = 'icon.png'\n");

        assert!(
            html.contains("<link rel=\"icon\" href=\"/assets/icon.png\" type=\"image/png\">"),
            "{html}"
        );
        assert!(html.contains("<img src=\"/assets/logo.svg\""), "{html}");
        assert!(temp.join("site/assets/icon.png").is_file());
        // A home page is not a guide: without guides the header links nothing but the API and
        // the playground.
        temp.write("home.md", "# Tiny\n\nA tiny library.\n");
        let html = index("[doc]\npath = 'lib'\nhome = 'home.md'\n");

        assert!(
            html.contains(">API</a><a href=\"/playground\">Playground</a>"),
            "{html}"
        );
    }

    #[test]
    fn heads_match_page_kinds_and_publication_version() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some((jacket, _)) = tools() else {
            return;
        };
        let temp = TempDir::new("doc-metadata");

        temp.write("jacket.toml", "[doc]\npath='lib'\nname='Tiny'\nbreadcrumb='std'\nurl='https://example.com'\nsite-name='Tiny std'\nog-image='https://example.com/og.png'\ncanonical-version='2'\n[[doc.page]]\nfile='guide.md'\nname='Guide'\n[[doc.section]]\nfile='rules.md'\nname='Rules'\n");
        temp.write(
            "lib/String/module.jai",
            "// Strings.\n\n// Trim & compare.\ntrim :: 42;\n",
        );
        temp.write("guide.md", "# Guide\n\nA short guide.\n");
        temp.write(
            "rules.md",
            "# Rules\n\nEvery rule.\n\n## Group\n\n### one\n\nThe first rule.\n",
        );
        let run = |version: &str| {
            Command::new(&jacket)
                .args([
                    "doc",
                    "--no-playground",
                    "--version",
                    version,
                    "--out",
                    "site",
                    "--emit-input",
                    "input",
                ])
                .current_dir(&temp)
                .env("JAIC_STDLIB", repo.join("stdlib"))
                .env("XDG_CACHE_HOME", temp.join("cache"))
                .env("LOCALAPPDATA", temp.join("cache"))
                .output()
                .unwrap()
        };

        for version in ["2", "1"] {
            let output = run(version);

            assert!(
                output.status.success(),
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let pages = [
                ("index.html", "Tiny std"),
                ("api/String.html", "String — Tiny"),
                ("api/String/trim.html", "String.trim — Tiny"),
                ("rules.html", "Rules — Tiny"),
                ("rules/one.html", "one — Tiny"),
                ("guides/guide.html", "Guide — Tiny"),
                ("404.html", "Page not found — Tiny"),
            ];

            for (path, title) in pages {
                let page = std::fs::read_to_string(temp.join("site").join(path)).unwrap();
                let head = page.split_once("</head>").unwrap().0;

                assert!(head.contains(&format!("<title>{title}</title>")), "{head}");
                let description = head
                    .split_once("name=\"description\" content=\"")
                    .unwrap()
                    .1
                    .split('"')
                    .next()
                    .unwrap();

                assert!(description.chars().count() <= 155);
                assert!(!description.contains(['<', '>']));

                for property in [
                    "og:title",
                    "og:description",
                    "og:site_name",
                    "og:type",
                    "og:image",
                ] {
                    assert!(head.contains(property), "{path}: {property}");
                }

                assert_eq!(head.contains("og:url"), path != "404.html");
                assert!(head.contains("summary_large_image"));
                assert!(head.contains("rel=\"icon\""));
                assert_eq!(
                    head.contains("content=\"noindex\""),
                    version == "1" || path == "404.html"
                );
                let folder = path.strip_suffix(".html").unwrap_or(path);
                let folder = if folder == "index" {
                    ""
                } else {
                    folder
                };
                let target = if version == "1" {
                    format!("https://example.com/versions/2/{folder}")
                } else {
                    format!("https://example.com/{folder}")
                };

                // A 404 is served at many URLs, so it has no canonical one.
                assert_eq!(
                    head.contains(&format!("rel=\"canonical\" href=\"{target}\"")),
                    path != "404.html"
                );

                if let Some((_, json)) = head.split_once("application/ld+json\">") {
                    let data: serde_json::Value =
                        serde_json::from_str(json.split_once("</script>").unwrap().0).unwrap();
                    let breadcrumbs = data
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|d| d["@type"] == "BreadcrumbList")
                        .unwrap();

                    assert_eq!(breadcrumbs["itemListElement"][0]["name"], "std");
                    assert_eq!(breadcrumbs["itemListElement"][1]["name"], "String");

                    if path.contains("/trim") {
                        assert_eq!(data[0]["@type"], "TechArticle");
                        assert_eq!(breadcrumbs["itemListElement"][2]["name"], "trim");
                    }
                }

                if path == "404.html" {
                    // Absolute from the base URL, so it works at any depth on any host.
                    assert!(page.contains("href=\"/api/String\""));
                    assert!(!page.contains("href=\"https://example.com/api/"));
                }
            }

            let sitemap = std::fs::read_to_string(temp.join("site/sitemap.xml")).unwrap();

            assert!(sitemap.contains("https://example.com/api/String/trim"));
            assert!(!sitemap.contains("404.html"));
            assert_eq!(
                std::fs::read_to_string(temp.join("site/robots.txt")).unwrap(),
                "Sitemap: https://example.com/sitemap.xml\n"
            );
        }
    }

    #[test]
    fn implicit_context_guide_keeps_ordinary_context_declarations_distinct() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((jacket, _)) = tools() else {
            return;
        };
        let temp = TempDir::new("doc-context");

        temp.write("jacket.toml", "[doc]\npath='lib'\nname='Tiny'\nhome='docs/home.md'\n[[doc.page]]\nfile='docs/spec/memory/context.md'\nname='Implicit context'\n");
        temp.write(
            "docs/home.md",
            "# Tiny\n\nRead the [implicit context](spec/memory/context.md).\n",
        );
        temp.write(
            "docs/spec/memory/context.md",
            "# Implicit context\n\n`#Context` is synthesized; `context` is active.\n",
        );
        temp.write("lib/Tiny/module.jai", "// An owned library.\n\n// An ordinary user type.\nContext :: struct { field: int; }\n\n// An alias to the program type.\nActive :: #Context;\n\n// Uses the implicit type.\nuse :: (active: *#Context, alias: *Active, ordinary: *Context) {}\n");

        for base in ["/", "/reference/"] {
            let output = Command::new(&jacket)
                .args([
                    "doc",
                    "--no-playground",
                    "--base-url",
                    base,
                    "--out",
                    "site",
                ])
                .current_dir(&temp)
                .env("JAIC_STDLIB", repo().join("stdlib"))
                .env("XDG_CACHE_HOME", temp.join("cache"))
                .env("LOCALAPPDATA", temp.join("cache"))
                .output()
                .unwrap();

            assert!(
                output.status.success(),
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let checked = Command::new(&jacket)
                .args(["doc", "--no-playground", "--check", "--base-url", base])
                .current_dir(&temp)
                .env("JAIC_STDLIB", repo().join("stdlib"))
                .env("XDG_CACHE_HOME", temp.join("cache"))
                .env("LOCALAPPDATA", temp.join("cache"))
                .output()
                .unwrap();

            assert!(
                checked.status.success(),
                "{}{}",
                String::from_utf8_lossy(&checked.stdout),
                String::from_utf8_lossy(&checked.stderr)
            );
            let home = std::fs::read_to_string(temp.join("site/index.html")).unwrap();

            assert!(home.contains(&format!("href=\"{base}guides/context\"")));
            assert!(temp.join("site/guides/context.html").is_file());
            let ordinary =
                std::fs::read_to_string(temp.join("site/api/Tiny/Context.html")).unwrap();

            assert!(ordinary.contains("An ordinary user type."));
            let signature = std::fs::read_to_string(temp.join("site/api/Tiny/use.html")).unwrap();

            assert!(signature.contains(&format!("href=\"{base}api/Tiny/Context\"")));
            assert!(signature.contains("(active: *#Context, alias: *<a"));
            let search: serde_json::Value = serde_json::from_slice(
                &std::fs::read(temp.join("site/search-index.json")).unwrap(),
            )
            .unwrap();
            let alias = search["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row[1] == "Active")
                .unwrap();

            assert_eq!(alias[2], "type");
            assert_eq!(alias[4], ":: #Context");
        }
    }

    #[test]
    fn private_foreign_helpers_and_documentation_sidebar_order_reach_html() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((jacket, _)) = tools() else {
            return;
        };
        let temp = TempDir::new("doc-private-foreign");

        temp.write("jacket.toml", "[doc]\npath='lib'\nname='Tiny'\n[[doc.category]]\nname='Standard library'\nmodules=['lib/**']\n[[doc.category]]\nname='Extensions'\nmodules=['lib/Ext']\n[[doc.page]]\nfile='guide.md'\nname='Guide'\n[[doc.section]]\nfile='tools.md'\nname='Tools'\n");
        temp.write("guide.md", "# Guide\n\nA guide.\n");
        temp.write("tools.md", "# Tools\n\nTool documentation.\n");
        temp.write("lib/Core/module.jai", "// Core.\n\nVALUE :: 1;\n");
        temp.write("lib/Ext/module.jai", "// An owned API with private native helpers.\n\nCase :: struct { value: int; }\npublic_call :: native_call;\n#scope_file\nlib :: #library \"native\";\nnative_call :: () #foreign lib;\n");

        for base in ["/", "/reference/"] {
            let output = Command::new(&jacket)
                .args([
                    "doc",
                    "--no-playground",
                    "--base-url",
                    base,
                    "--out",
                    "site",
                ])
                .current_dir(&temp)
                .env("JAIC_STDLIB", repo().join("stdlib"))
                .env("XDG_CACHE_HOME", temp.join("cache"))
                .env("LOCALAPPDATA", temp.join("cache"))
                .output()
                .unwrap();

            assert!(
                output.status.success(),
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let home = std::fs::read_to_string(temp.join("site/index.html")).unwrap();
            let positions: Vec<_> = ["Guides", "Tools", "Standard library", "Extensions"]
                .iter()
                .map(|label| {
                    home.find(&format!("<div class=\"nav-h\">{label}</div>"))
                        .unwrap()
                })
                .collect();

            assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
            let case = std::fs::read_to_string(temp.join("site/api/Ext/Case.html")).unwrap();

            assert!(!case.contains("class=\"badge foreign\""));
            let foreign =
                std::fs::read_to_string(temp.join("site/api/Ext/public_call.html")).unwrap();

            assert!(foreign.contains("class=\"badge foreign\""));
            let search: serde_json::Value = serde_json::from_slice(
                &std::fs::read(temp.join("site/search-index.json")).unwrap(),
            )
            .unwrap();
            let items = search["items"].as_array().unwrap();
            let flags = |name| {
                items.iter().find(|row| row[1] == name).unwrap()[6]
                    .as_u64()
                    .unwrap()
            };

            assert_eq!(flags("Case") & 2, 0);
            assert_eq!(flags("public_call") & 2, 2);
            assert!(home.contains(&format!("href=\"{base}guides/guide\"")));
        }
    }

    #[test]
    fn a_book_has_its_own_sidebar_header_link_and_prerun_editor_blocks() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((jacket, _)) = tools() else {
            return;
        };
        let temp = TempDir::new("doc-book");

        temp.write("jacket.toml", "[doc]\npath='lib'\nname='Tiny'\n[[doc.page]]\nfile='guide.md'\nname='Guide'\n[doc.book]\nfile='book/README.md'\n");
        temp.write("guide.md", "# Guide\n\n```jai\nnot :: run;\n```\n\n```jai editor\n#import \"Basic\";\nmain :: () { print(\"opted in\\n\"); }\n```\n");
        temp.write(
            "book/README.md",
            "# The book\n\n## First steps\n\n1. [Hello](hello.md): a program.\n",
        );
        temp.write("book/hello.md", "# Hello\n\nBack to the [contents](README.md).\n\n## Printing\n\n```jai\n#import \"Basic\";\nmain :: () { print(\"1 < 2\\n\"); }\n```\n\n```jai fragment\nx := 1;\n```\n\n```jai compile_fail\nmain :: () { y: int = \"text\"; }\n```\n\n```jai program=calc.jai\nadd :: (a: int, b: int) -> int {\n    return a + b;\n}\n```\n");
        temp.write("book/calc.jai", "#import \"Basic\";\n\nmain :: () {\n    print(\"sum %\\n\", add(1, 2));\n}\n\nadd :: (a: int, b: int) -> int {\n    return a + b;\n}\n");
        temp.write("lib/Core/module.jai", "// Core.\n\nVALUE :: 1;\n");
        let output = Command::new(&jacket)
            .args(["doc", "--no-playground", "--out", "site"])
            .current_dir(&temp)
            .env("JAIC_STDLIB", repo().join("stdlib"))
            .env("XDG_CACHE_HOME", temp.join("cache"))
            .env("LOCALAPPDATA", temp.join("cache"))
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let read = |path: &str| std::fs::read_to_string(temp.join("site").join(path)).unwrap();
        let chapter = read("learn/hello.html");
        let home = read("index.html");

        // The header links to the book on every page; only the book's pages list its chapters.
        assert!(home.contains("href=\"/learn\""), "{home}");
        assert!(!home.contains("First steps"));
        assert!(
            chapter.contains("<div class=\"nav-h\">Learn</div>"),
            "{chapter}"
        );
        assert!(chapter.contains("<summary>First steps</summary>"));
        assert!(chapter.contains("href=\"/learn/hello\" aria-current=\"page\""));
        assert!(!chapter.contains("nav-h\">Guides<"));
        assert!(chapter.contains("href=\"/learn\">contents</a>"));
        // Its sections are in the outline.
        assert!(chapter.contains("<a href=\"#printing\">Printing</a>"));
        // Blocks show what the build printed; a fragment stays code; a failure is meant.
        assert!(
            chapter.contains("title=\"Ran\"></span><pre>1 &lt; 2</pre>"),
            "{chapter}"
        );
        assert_eq!(chapter.matches("<figure class=\"ex\">").count(), 2);
        assert!(chapter.contains("<div class=\"ex-out bad\" role=\"status\"><span class=\"ex-st\" role=\"img\" aria-label=\"Failed\""));
        // A block showing part of a program holds all of it, shows its own lines, and ran as the
        // whole program.
        assert!(
            chapter.contains("<figure class=\"ex\" data-first=\"7\">"),
            "{chapter}"
        );
        assert!(chapter.contains("<span class=\"ln\" hidden>"));
        assert!(chapter.contains(">6 more above</button>"));
        assert!(chapter.contains("title=\"Ran\"></span><pre>sum 3</pre>"));
        let guide = read("guides/guide.html");

        assert!(
            guide.contains("title=\"Ran\"></span><pre>opted in</pre>"),
            "{guide}"
        );
        assert_eq!(guide.matches("<figure class=\"ex\">").count(), 1);
        let contents = read("learn.html");

        assert!(
            contents.contains("href=\"/learn/hello\">Hello</a>"),
            "{contents}"
        );
        // A block that fails without saying so stops the build.
        temp.write(
            "book/hello.md",
            "# Hello\n\n```jai\nmain :: () { y: int = \"text\"; }\n```\n",
        );
        let failed = Command::new(&jacket)
            .args(["doc", "--no-playground", "--out", "site"])
            .current_dir(&temp)
            .env("JAIC_STDLIB", repo().join("stdlib"))
            .env("XDG_CACHE_HOME", temp.join("cache"))
            .env("LOCALAPPDATA", temp.join("cache"))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&failed.stderr);

        assert!(!failed.status.success());
        assert!(
            stderr.contains("book/hello.md:3: example failed"),
            "{stderr}"
        );
        // So does a block whose lines are not in the program it names.
        temp.write(
            "book/hello.md",
            "# Hello\n\n```jai program=calc.jai\nadd :: (a: int) -> int {\n```\n",
        );
        let failed = Command::new(&jacket)
            .args(["doc", "--no-playground", "--out", "site"])
            .current_dir(&temp)
            .env("JAIC_STDLIB", repo().join("stdlib"))
            .env("XDG_CACHE_HOME", temp.join("cache"))
            .env("LOCALAPPDATA", temp.join("cache"))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&failed.stderr);

        assert!(!failed.status.success());
        assert!(
            stderr.contains(
                "book/hello.md:3: a block of program=calc.jai: its lines are not in the program"
            ),
            "{stderr}"
        );
    }

    #[test]
    fn a_checked_file_that_is_not_a_page_still_shows_lines_of_its_program() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((jacket, _)) = tools() else {
            return;
        };
        let temp = TempDir::new("doc-program-lines");

        temp.write(
            "jacket.toml",
            "[doc]\npath='lib'\nname='Tiny'\nconsole-files=['notes/a.md']\n",
        );
        temp.write("lib/Core/module.jai", "// Core.\n\nVALUE :: 1;\n");
        temp.write(
            "notes/calc.jai",
            "add :: (a: int) -> int {\n    return a;\n}\n",
        );
        let check = |block: &str| {
            temp.write(
                "notes/a.md",
                format!("# A\n\n```jai fragment program=calc.jai\n{block}\n```\n"),
            );
            Command::new(&jacket)
                .args(["doc", "--no-playground", "--check"])
                .current_dir(&temp)
                .env("JAIC_STDLIB", repo().join("stdlib"))
                .env("XDG_CACHE_HOME", temp.join("cache"))
                .env("LOCALAPPDATA", temp.join("cache"))
                .output()
                .unwrap()
        };

        assert!(check("    return a;").status.success());

        let failed = check("    return b;");
        let stderr = String::from_utf8_lossy(&failed.stderr);

        assert!(!failed.status.success(), "{stderr}");
        assert!(
            stderr.contains(
                "notes/a.md:3: a block of program=calc.jai: its lines are not in the program"
            ),
            "{stderr}"
        );
    }

    #[test]
    fn every_kind_of_page_has_the_shared_breadcrumb_above_its_title() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((jacket, _)) = tools() else {
            return;
        };
        let temp = TempDir::new("doc-crumbs");

        temp.write("jacket.toml", "[doc]\npath='lib'\nname='Tiny'\n[[doc.page]]\nfile='guide.md'\nname='Guide'\n[[doc.section]]\nfile='tools.md'\nname='Tools'\n[doc.book]\nfile='book/README.md'\n[doc.spec]\nfile='spec/README.md'\n");
        temp.write("guide.md", "# Guide\n\nText.\n");
        temp.write(
            "tools.md",
            "# Tools\n\nIntro.\n\n## Build\n\n### jacket build\n\nBuilds.\n",
        );
        temp.write(
            "book/README.md",
            "# The book\n\n## First steps\n\n1. [Hello](hello.md): a program.\n",
        );
        temp.write("book/hello.md", "# Hello\n\nText.\n");
        temp.write(
            "spec/README.md",
            "# Specification\n\nThe rules.\n\n## Basics\n\n- [Defer](defer.md): The `defer` statement.\n",
        );
        temp.write("spec/defer.md", "# defer\n\nA statement.\n");
        temp.write("lib/Core/module.jai", "// Core.\n\nVALUE :: 1;\n");
        let output = Command::new(&jacket)
            .args(["doc", "--no-playground", "--out", "site"])
            .current_dir(&temp)
            .env("JAIC_STDLIB", repo().join("stdlib"))
            .env("XDG_CACHE_HOME", temp.join("cache"))
            .env("LOCALAPPDATA", temp.join("cache"))
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let read = |path: &str| std::fs::read_to_string(temp.join("site").join(path)).unwrap();
        let nav = "<nav class=\"crumbs\" aria-label=\"Breadcrumb\"><ol class=\"crumb-list\">";
        // The breadcrumb comes first in the page, then the title; its last entry is the page and
        // is not a link.
        let crumbs = |html: &str| {
            let start = html
                .find(nav)
                .unwrap_or_else(|| panic!("no breadcrumb: {html}"));
            let end = start + html[start..].find("</nav>").unwrap();

            assert!(start < html.find("<h1").unwrap(), "{html}");
            html[start..end].to_owned()
        };

        // A specification page: the section, the part, the page.
        let defer = crumbs(&read("specification/defer.html"));

        assert!(
            defer.contains("<li class=\"crumb\"><a class=\"crumb-link\" href=\"/specification\">Specification</a></li>"),
            "{defer}"
        );
        assert!(
            defer.contains("<li class=\"crumb\"><a class=\"crumb-link\" href=\"/specification#basics\">Basics</a></li>"),
            "{defer}"
        );
        assert!(
            defer.ends_with(
                "<li class=\"crumb\"><span aria-current=\"page\">Defer</span></li></ol>"
            ),
            "{defer}"
        );
        // A Learn page.
        let hello = crumbs(&read("learn/hello.html"));

        assert!(
            hello.contains("<a class=\"crumb-link\" href=\"/learn\">Learn</a>"),
            "{hello}"
        );
        assert!(
            hello.contains("<a class=\"crumb-link\" href=\"/learn#first-steps\">First steps</a>"),
            "{hello}"
        );
        assert!(
            hello.ends_with("<span aria-current=\"page\">Hello</span></li></ol>"),
            "{hello}"
        );
        // A page of a section split from one file, and a plain guide page.
        let build = crumbs(&read("tools/jacket-build.html"));

        assert!(
            build.contains("<a class=\"crumb-link\" href=\"/tools\">Tools</a>"),
            "{build}"
        );
        assert!(
            build.contains("<a class=\"crumb-link\" href=\"/tools#build\">Build</a>"),
            "{build}"
        );
        assert!(
            build.ends_with("<span aria-current=\"page\">jacket build</span></li></ol>"),
            "{build}"
        );
        let guide = crumbs(&read("guides/guide.html"));

        assert!(guide.contains("<span>Guides</span>"), "{guide}");
        assert!(
            guide.ends_with("<span aria-current=\"page\">Guide</span></li></ol>"),
            "{guide}"
        );
        // An API module page and one of its items.
        let module = crumbs(&read("api/Core.html"));

        assert!(
            module.ends_with("<span aria-current=\"page\">Core</span></li></ol>"),
            "{module}"
        );
        let item = crumbs(&read("api/Core/VALUE.html"));

        assert!(
            item.contains("<a class=\"crumb-link\" href=\"/api/Core\">Core</a>"),
            "{item}"
        );
        assert!(
            item.ends_with("<span class=\"mono\" aria-current=\"page\">VALUE</span></li></ol>"),
            "{item}"
        );
        // A contents page is the top of its section and has none, and neither has the front page.
        assert!(!read("specification.html").contains("aria-label=\"Breadcrumb\""));
        assert!(!read("learn.html").contains("aria-label=\"Breadcrumb\""));
        assert!(!read("tools.html").contains("aria-label=\"Breadcrumb\""));
        assert!(!read("index.html").contains("aria-label=\"Breadcrumb\""));
    }

    #[test]
    fn a_spec_has_a_header_link_after_the_book_a_folded_sidebar_and_plain_code() {
        let _serial = RUN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((jacket, _)) = tools() else {
            return;
        };
        let temp = TempDir::new("doc-spec");

        temp.write("jacket.toml", "[doc]\npath='lib'\nname='Tiny'\n[doc.book]\nfile='book/README.md'\n[doc.spec]\nfile='spec/README.md'\n");
        temp.write(
            "book/README.md",
            "# The book\n\n## First steps\n\n1. [Hello](hello.md): a program.\n",
        );
        temp.write("book/hello.md", "# Hello\n\nText.\n");
        temp.write(
            "spec/README.md",
            "# Spec\n\nThe rules.\n\n## Basics\n\n- [Defer](basics/defer.md): The `defer` statement.\n\n## Types\n\n- [Pointers](types/pointers.md): Pointers.\n",
        );
        temp.write(
            "spec/basics/defer.md",
            "# defer\n\nA statement.[\\[1\\]](#ref-1)\n\n## Forms\n\n```jai\ndefer x = 1;\n```\n\n```jai editor\n#import \"Basic\";\nmain :: () { print(\"opted in\\n\"); }\n```\n\n## Forms\n\nSee [pointers](../types/pointers.md#pointer-types).\n\n## References\n\n1. {#ref-1} [A video, at 0:01](https://example.com/v?t=1s)\n",
        );
        temp.write(
            "spec/types/pointers.md",
            "# Pointers\n\n## Pointer types\n\nText.\n",
        );
        temp.write("lib/Core/module.jai", "// Core.\n\nVALUE :: 1;\n");
        let run = || {
            Command::new(&jacket)
                .args(["doc", "--no-playground", "--out", "site"])
                .current_dir(&temp)
                .env("JAIC_STDLIB", repo().join("stdlib"))
                .env("XDG_CACHE_HOME", temp.join("cache"))
                .env("LOCALAPPDATA", temp.join("cache"))
                .output()
                .unwrap()
        };
        let output = run();

        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let read = |path: &str| std::fs::read_to_string(temp.join("site").join(path)).unwrap();
        let home = read("index.html");
        let defer = read("specification/defer.html");

        // The header links to the book, then the spec, on every page.
        let learn = home.find("href=\"/learn\"").expect("a Learn link");

        assert!(
            home.find("href=\"/specification\"").unwrap() > learn,
            "{home}"
        );
        // Only the spec's pages list its groups, folded but for the page's own.
        assert!(!home.contains("<summary>Basics</summary>"));
        assert!(
            defer.contains("<div class=\"nav-h\">Specification</div>"),
            "{defer}"
        );
        assert!(defer.contains("<summary>Basics</summary>"));
        assert!(defer.contains("<summary>Types</summary>"));
        assert!(defer.contains("href=\"/specification/defer\" aria-current=\"page\""));
        // A reference number links to its entry in the list at the page's end.
        assert!(defer.contains("href=\"#ref-1\""), "{defer}");
        assert!(defer.contains("<span id=\"ref-1\"></span>"), "{defer}");
        assert!(defer.contains("href=\"/specification/pointers#pointer-types\""));
        // A repeated heading gets its own id, as on GitHub.
        assert!(defer.contains("id=\"forms\""));
        assert!(defer.contains("id=\"forms-1\""), "{defer}");
        assert!(defer.contains("<a href=\"#forms-1\">Forms</a>"), "{defer}");
        // A Jai block is not an editor unless it says so.
        assert_eq!(defer.matches("<figure class=\"ex\"").count(), 1, "{defer}");
        // The contents page is the first page of the reading order.
        assert!(defer.contains("href=\"/specification\""));
        assert!(
            read("specification.html").contains("href=\"/specification/pointers\">Pointers</a>")
        );
        // A spec whose contents file is missing says where the pages come from.
        std::fs::remove_file(temp.join("spec/README.md")).unwrap();
        let failed = run();
        let stderr = String::from_utf8_lossy(&failed.stderr);

        assert!(!failed.status.success());
        assert!(stderr.contains("[doc.spec]"), "{stderr}");
        assert!(stderr.contains("jacket-doc.md#specification"), "{stderr}");
    }
}
