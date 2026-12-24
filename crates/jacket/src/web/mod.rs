//! `jacket build --target web`: builds the program for the browser as a WebAssembly module
//! (`jaic -target wasm32-unknown-web`; `--target web64` makes it a Memory64 one,
//! `wasm64-unknown-web`) and writes a page that runs it, with the JavaScript that gives it WebGPU,
//! input, sound, WebSocket, WASI and its assets (`docs/targets/wasm-target.md`).
//!
//! The folder it writes is the whole site: serve it over http and open `index.html`.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use jacket_config::Loaded;
use jacket_dep::target_triples;

use crate::compile::{self, Context};

/// The page and its loader, with the program's name in them.
const INDEX: &str = include_str!("page/index.html");
const LOADER: &str = include_str!("page/loader.mjs");

/// The JavaScript the loader imports, as the playground's browser bundle ships it.
const GLUE: [(&str, &str); 9] = [
    (
        "aot_host.mjs",
        include_str!("../../../jai-wasm/js/aot_host.mjs"),
    ),
    (
        "wasi_host.mjs",
        include_str!("../../../jai-wasm/js/wasi_host.mjs"),
    ),
    (
        "wasm_imports.mjs",
        include_str!("../../../jai-wasm/js/wasm_imports.mjs"),
    ),
    (
        "engine.mjs",
        include_str!("../../../jai-wasm/js/engine.mjs"),
    ),
    (
        "webgpu_host.mjs",
        include_str!("../../../jai-wasm/js/webgpu_host.mjs"),
    ),
    (
        "webgpu_bindings.generated.mjs",
        include_str!("../../../jai-wasm/js/webgpu_bindings.generated.mjs"),
    ),
    (
        "canvas_input.mjs",
        include_str!("../../../jai-wasm/js/canvas_input.mjs"),
    ),
    (
        "audio_host.mjs",
        include_str!("../../../jai-wasm/js/audio_host.mjs"),
    ),
    (
        "websocket_host.mjs",
        include_str!("../../../jai-wasm/js/websocket_host.mjs"),
    ),
];

/// Whether `args` ask for the web target (`--target web`, `-target web`, or `web64`).
pub(crate) fn selected(args: &[OsString]) -> bool {
    crate::target_words::selected(args, "web") || crate::target_words::selected(args, "web64")
}

/// The triple a command line asks for: `web64` is the Memory64 build, `web` the 32-bit one.
fn triple(args: &[OsString]) -> &'static str {
    if crate::target_words::selected(args, "web64") {
        target_triples::WEB64
    } else {
        target_triples::WEB
    }
}

/// `args` without the words that select the web target.
fn without_target(args: &[OsString]) -> Vec<OsString> {
    crate::target_words::replace(
        &crate::target_words::replace(args, "web", &[]),
        "web64",
        &[],
    )
}

/// `args` for `jacket check --target web`: the target becomes the triple, so the program is
/// checked as the page's program, and nothing is linked.
pub(crate) fn for_check(args: &[OsString]) -> Vec<OsString> {
    let triple = triple(args);

    crate::target_words::replace(
        &crate::target_words::replace(args, "web64", &["-target", triple]),
        "web",
        &["-target", triple],
    )
}

/// The files a build wrote.
struct Made {
    wasm: PathBuf,
    index: PathBuf,
}

/// `jacket build --target web`.
pub(crate) fn build(args: &[OsString], ctx: &Context) -> std::process::ExitCode {
    match try_build(args, ctx) {
        Ok(made) => {
            crate::status::row("wasm", crate::shown::path(&made.wasm, ctx.cwd));
            crate::status::row("page", crate::shown::path(&made.index, ctx.cwd));
            crate::status::row(
                "serve",
                format!(
                    "python3 -m http.server -d {}",
                    crate::shown::path(made.index.parent().unwrap_or(Path::new(".")), ctx.cwd)
                ),
            );

            std::process::ExitCode::SUCCESS
        }
        Err(message) => crate::commands::fail(message),
    }
}

fn try_build(args: &[OsString], ctx: &Context) -> Result<Made, String> {
    let jaic = crate::tools::locate(crate::tools::JAIC, "jacket build")?;
    let rest = without_target(args);
    let main = compile::named_input(&rest)
        .map(|input| ctx.cwd.join(input))
        .or_else(|| compile::entry(ctx))
        .ok_or("`--target web` needs a program: name a .jai file, or run it in a project with an entry")?;
    let project = ctx.loaded.map_or(ctx.cwd, Loaded::dir);
    let named = program_name(&main, ctx.loaded, compile::named_input(&rest).is_some());
    let session = crate::output::Session::open(project, ctx.loaded.map(|l| &l.config), ctx.cwd)?;
    let (out, stage) = session.packaged("web", &ctx.profile.name)?;
    let site = site_folder(&main, project, ctx);
    let (out, stage) = (out.join(&site), stage.join(&site));

    for folder in [&out, &stage] {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("cannot create `{}`: {e}", folder.display()))?;
    }

    let wasm_name = format!("{named}.wasm");
    let mut argv = compile::jaic_argv(false, &rest, ctx)?;

    // What the build wrote is what it finds below, not a module an earlier build left.
    for module in modules(&out)? {
        std::fs::remove_file(&module)
            .map_err(|e| format!("cannot replace `{}`: {e}", module.display()))?;
    }

    argv.extend(["-target", triple(args), "-exe", &wasm_name, "-output_path"].map(OsString::from));
    argv.push(out.clone().into());
    argv.extend(["-intermediate_path".into(), stage.clone().into()]);

    let mut env = vec![(jacket_config::env::PROJECT.name, OsString::from(&named))];

    env.extend(crate::tools::driver_env());
    let code = crate::tools::status(jaic.as_os_str(), &argv, &env)
        .map_err(|e| format!("could not start `jaic`: {e}"))?;

    if code != 0 {
        return Err("`jaic` failed".into());
    }

    let wasm = written_module(&out)?;
    let name = wasm
        .file_stem()
        .map_or(named, |stem| stem.to_string_lossy().into_owned());
    let index = write_page(&out, &name, &format!("{name}.wasm"))?;

    copy_assets(&assets_folder(&main, ctx.loaded), &out.join("assets"))?;

    Ok(Made {
        wasm,
        index,
    })
}

/// The `.wasm` files in `folder`, sorted.
fn modules(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let read = |e: std::io::Error| format!("cannot read `{}`: {e}", folder.display());
    let mut found = Vec::new();

    for entry in std::fs::read_dir(folder).map_err(read)? {
        let path = entry.map_err(read)?.path();

        if path.extension().is_some_and(|ext| ext == "wasm") {
            found.push(path);
        }
    }

    found.sort();
    Ok(found)
}

/// The module the build wrote to `out`. A program named on the command line is written as `-exe` says;
/// a build file names its own program, so the one module there is the one to package. A build that
/// writes none, or several, has no page to make.
fn written_module(out: &Path) -> Result<PathBuf, String> {
    let mut found = modules(out)?;

    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(format!(
            "the build wrote no `.wasm` module to `{}`: a build file writes its program to the output folder it is given",
            out.display()
        )),
        n => Err(format!(
            "the build wrote {n} `.wasm` modules to `{}`: `--target web` packages one program",
            out.display()
        )),
    }
}

/// What the program is called: its file's name when the command names one, else the project's.
fn program_name(main: &Path, loaded: Option<&Loaded>, named: bool) -> String {
    // `games/hello/main.jai` is `hello`: a program file called `main` says nothing.
    let stem = || {
        let file = main.file_stem()?.to_string_lossy().into_owned();
        let folder = || {
            main.parent()?
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        };

        if file == "main" {
            folder().or(Some(file))
        } else {
            Some(file)
        }
    };
    let project = || {
        loaded.and_then(|loaded| {
            loaded.config.package.name.clone().or_else(|| {
                loaded
                    .dir()
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
        })
    };
    let name = if named {
        stem().or_else(project)
    } else {
        project().or_else(stem)
    };

    name.unwrap_or_else(|| "game".into())
}

/// Where under `out/web/<profile>` the site of the program `main` goes, so that programs in
/// different folders do not replace each other's: nowhere further for the project's entry or a
/// program in the project folder, else the program's folder as it is in the project (its name, for
/// one outside it).
fn site_folder(main: &Path, project: &Path, ctx: &Context) -> PathBuf {
    let real = |path: &Path| jaic::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let main = real(main);

    if compile::entry(ctx).is_some_and(|entry| real(&entry) == main) {
        return PathBuf::new();
    }

    let Some(folder) = main.parent() else {
        return PathBuf::new();
    };

    match folder.strip_prefix(real(project)) {
        Ok(inside) => inside.to_path_buf(),
        Err(_) => folder.file_name().map_or_else(PathBuf::new, PathBuf::from),
    }
}

/// The folder whose files the game loads: `assets/` in the project, else beside the program.
fn assets_folder(main: &Path, loaded: Option<&Loaded>) -> PathBuf {
    let beside = main.parent().unwrap_or(Path::new(".")).join("assets");

    loaded
        .map(|loaded| loaded.dir().join("assets"))
        .filter(|project| project.is_dir())
        .unwrap_or(beside)
}

/// Writes the page, its loader and the JavaScript beside the module. Returns `index.html`.
fn write_page(out: &Path, name: &str, wasm: &str) -> Result<PathBuf, String> {
    let write = |file: &str, text: &str| {
        std::fs::write(out.join(file), text).map_err(|e| format!("cannot write `{file}`: {e}"))
    };
    let page = INDEX
        .replace("{{title}}", &escape(name))
        .replace("{{wasm}}", &escape(wasm));

    write("index.html", &page)?;
    write("loader.mjs", LOADER)?;

    for (file, text) in GLUE {
        write(file, text)?;
    }

    Ok(out.join("index.html"))
}

/// `text` safe in HTML text and in a double-quoted attribute.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Copies the game's files (when it has any) to where the page fetches them from, replacing what an
/// earlier build left there.
fn copy_assets(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        std::fs::remove_dir_all(to)
            .map_err(|e| format!("cannot replace `{}`: {e}", to.display()))?;
    }

    if !from.is_dir() {
        return Ok(());
    }

    copy_folder(from, to)
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("cannot write `{}`: {e}", to.display()))?;

    for entry in
        std::fs::read_dir(from).map_err(|e| format!("cannot read `{}`: {e}", from.display()))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());

        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)
                .map_err(|e| format!("cannot copy `{}`: {e}", entry.path().display()))?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_web_target_is_found_and_a_check_gets_the_triple() {
        assert!(selected(&args(&["main.jai", "--target", "web"])));
        assert!(!selected(&args(&["--target", "android"])));
        assert_eq!(
            for_check(&args(&["a.jai", "--target", "web", "-quiet"])),
            args(&["a.jai", "-target", "wasm32-unknown-web", "-quiet"])
        );
    }

    #[test]
    fn web64_is_the_memory64_build_and_web_the_32_bit_one() {
        assert!(selected(&args(&["--target", "web64"])));
        assert_eq!(
            triple(&args(&["a.jai", "--target", "web"])),
            "wasm32-unknown-web"
        );
        assert_eq!(
            triple(&args(&["a.jai", "--target=web64"])),
            "wasm64-unknown-web"
        );
        assert_eq!(
            for_check(&args(&["a.jai", "--target", "web64"])),
            args(&["a.jai", "-target", "wasm64-unknown-web"])
        );
        assert_eq!(
            without_target(&args(&["a.jai", "--target", "web64", "-quiet"])),
            args(&["a.jai", "-quiet"])
        );
    }

    #[test]
    fn the_program_is_named_for_its_file_when_one_is_named_and_for_the_project_otherwise() {
        let main = Path::new("/work/games/hello/main.jai");

        // A file called `main` is named for its folder.
        assert_eq!(program_name(main, None, true), "hello");
        assert_eq!(program_name(main, None, false), "hello");
        assert_eq!(
            program_name(Path::new("/work/demo.jai"), None, true),
            "demo"
        );
    }

    #[test]
    fn the_name_is_safe_in_html() {
        assert_eq!(escape("a<b>&\"c"), "a&lt;b&gt;&amp;&quot;c");
    }

    #[test]
    fn every_javascript_file_shipped_is_imported_by_the_loader_or_by_another() {
        for (file, _) in GLUE.iter().filter(|(file, _)| *file != "aot_host.mjs") {
            let quoted = format!("\"./{file}\"");

            assert!(
                LOADER.contains(&quoted) || GLUE.iter().any(|(_, text)| text.contains(&quoted)),
                "{file} is not imported"
            );
        }

        assert!(INDEX.contains("{{wasm}}") && INDEX.contains("loader.mjs"));
        // Extensions/Http works without a page option, and sends none of the origin's credentials.
        assert!(LOADER.contains(r#"http: { credentials: "omit" }"#));
    }
}
