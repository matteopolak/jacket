//! `jacket dep` with libraries built from recipes, against a local web server and local
//! repositories.
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use test_support::toolchain;

use crate::dep_support::{Origin, Project, Run};

#[path = "dep_bindings/built.rs"]
mod built;
#[path = "dep_bindings/machine.rs"]
mod machine;

/// Serves source archives by path and remembers what was asked for.
#[derive(Clone)]
struct Server {
    address: String,
    files: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server {
            address: format!("http://{}", listener.local_addr().unwrap()),
            files: Arc::default(),
            asked: Arc::default(),
        };
        let shared = server.clone();

        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0; 4096];
                let read = stream.read(&mut request).unwrap_or(0);
                let line = String::from_utf8_lossy(&request[..read]).into_owned();
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                let body = shared.files.lock().unwrap().get(&path).cloned();
                let status = if body.is_some() {
                    "200 OK"
                } else {
                    "404 Not Found"
                };
                let body = body.unwrap_or_default();

                shared.asked.lock().unwrap().push(path);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });

        server
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

/// A project, with the recipes `small` and `other` whose releases are 1.0.0, 1.1.0 and 2.0.0;
/// 1.0.0 is the one each recipe has tested and jacket ships.
struct World {
    project: Project,
    server: Server,
    recipes: PathBuf,
}

/// A `.tar.gz` of the folder `<name>-<version>` holding a one-function library.
fn archive(root: &Path, name: &str, version: &str, answer: u32) -> Vec<u8> {
    let folder = format!("{name}-{version}");
    let dir = root.join("archives").join(&folder);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{name}.h")),
        format!("int {name}_answer(void);\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{name}.c")),
        format!("int {name}_answer(void) {{ return {answer}; }}\n"),
    )
    .unwrap();
    let out = root.join("archives").join(format!("{folder}.tar.gz"));
    let status = Command::new("tar")
        .arg("-czf")
        .arg(&out)
        .arg("-C")
        .arg(root.join("archives"))
        .arg(&folder)
        .status()
        .unwrap();

    assert!(status.success());
    std::fs::read(out).unwrap()
}

impl World {
    fn new() -> World {
        let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");
        let root = project.root.path().to_path_buf();
        let server = Server::start();
        let recipes = root.join("recipes");

        std::fs::create_dir_all(&recipes).unwrap();

        for (name, module) in [("small", "Small"), ("other", "Other")] {
            let origin = Origin::new(&root, name, &[("README", "upstream\n")]);
            let mut tested = String::new();

            for (version, answer) in [("1.0.0", 10), ("1.1.0", 11), ("2.0.0", 20)] {
                let bytes = archive(&root, name, version, answer);

                if version == "1.0.0" {
                    let path = root.join("archives").join(format!("{name}-1.0.0.tar.gz"));

                    tested = jacket_dep::sha256::of_file(&path).unwrap();
                }

                server
                    .files
                    .lock()
                    .unwrap()
                    .insert(format!("/{name}-{version}.tar.gz"), bytes);
                origin.release(&format!("v{version}"), &[("VERSION", version)]);
            }

            let text = format!(
                r#"description = "answers, {name}"
module = "{module}"
default = "1.0.0"

[source]
tag = "v{{version}}"
url = "{address}/{name}-{{version}}.tar.gz"
root = "{name}-{{version}}"
repository = "{repository}"

[versions]
"1.0.0" = "{tested}"

[bindings]
headers = ["{name}.h"]
library = "lib{name}"

[build]
exports = ["{name}_"]
units = ["{name}.c"]
"#,
                address = server.address,
                repository = origin.url(),
            );

            std::fs::write(recipes.join(format!("{name}.toml")), text).unwrap();
        }

        World {
            project,
            server,
            recipes,
        }
    }

    fn jacket(&self, args: &[&str]) -> Run {
        self.jacket_with(args, &[])
    }

    fn jacket_with(&self, args: &[&str], env: &[(&str, &str)]) -> Run {
        let stdlib = test_support::repo::stdlib();
        let mut all = vec![
            ("JACKET_RECIPES", self.recipes.to_str().unwrap()),
            ("JAIC_STDLIB", stdlib.to_str().unwrap()),
        ];

        all.extend_from_slice(env);
        self.project.jacket_env(args, &all)
    }

    /// `jacket dep sync` with a generator that cannot run, which gets as far as the fetch.
    fn fetch(&self) -> Run {
        let dummy = self.project.root.path().join("not-a-generator");

        std::fs::write(&dummy, "").unwrap();
        self.jacket_with(
            &["dep", "sync"],
            &[("JACKET_BINDGEN", dummy.to_str().unwrap())],
        )
    }

    fn main(&self, text: &str) {
        std::fs::write(self.project.dir.join("main.jai"), text).unwrap();
    }

    fn hash(&self, file: &str) -> String {
        jacket_dep::sha256::of_file(&self.project.root.path().join("archives").join(file)).unwrap()
    }

    /// Replaces the files of `name` 1.0.0, the hash its recipe pins, and `from` with `to` in it.
    fn source(&self, name: &str, files: &[(&str, &str)], changes: &[(&str, &str)]) {
        let archives = self.project.root.path().join("archives");
        let folder = format!("{name}-1.0.0");
        let archive = format!("{folder}.tar.gz");
        let old = self.hash(&archive);

        for (file, text) in files {
            std::fs::write(archives.join(&folder).join(file), text).unwrap();
        }

        let status = Command::new("tar")
            .arg("-czf")
            .arg(archives.join(&archive))
            .arg("-C")
            .arg(&archives)
            .arg(&folder)
            .status()
            .unwrap();

        assert!(status.success());
        self.server.files.lock().unwrap().insert(
            format!("/{archive}"),
            std::fs::read(archives.join(&archive)).unwrap(),
        );
        self.recipe(name, &[(&old, &self.hash(&archive))]);
        self.recipe(name, changes);
    }

    /// Changes the text of a recipe.
    fn recipe(&self, name: &str, changes: &[(&str, &str)]) {
        let file = self.recipes.join(format!("{name}.toml"));
        let mut text = std::fs::read_to_string(&file).unwrap();

        for (from, to) in changes {
            assert!(text.contains(from), "{from}");
            text = text.replace(from, to);
        }

        std::fs::write(&file, text).unwrap();
    }

    /// Has `other` need `small`: `small` counts, and `other` counts with it.
    fn dependent(&self) {
        self.source(
            "small",
            &[
                (
                    "small.h",
                    "typedef struct { int step; } Small_Step;\nint small_count(Small_Step *step);\n",
                ),
                (
                    "small.c",
                    "#include \"small.h\"\nstatic int count;\n\
                     int small_count(Small_Step *step) { count += step->step; return count; }\n",
                ),
            ],
            &[],
        );
        self.source(
            "other",
            &[
                (
                    "other.h",
                    "#include <small.h>\nint other_count(Small_Step *step);\n",
                ),
                (
                    "other.c",
                    "#include \"other.h\"\n\
                     int other_count(Small_Step *step) { return small_count(step); }\n",
                ),
            ],
            &[
                (
                    "[versions]",
                    "[dependencies]\nsmall = \">=1\"\n\n[versions]",
                ),
                ("[bindings]", "[bindings]\nincludes = [\"@small\"]"),
                ("[build]", "[build]\ninclude = [\"@small\"]"),
            ],
        );
    }

    /// A git package that requires `range` of `small`.
    fn package(&self, name: &str, range: &str) -> Origin {
        let manifest =
            format!("[dependencies]\nsmall = {{ bindings = \"small\", version = \"{range}\" }}\n");
        let origin = Origin::new(
            self.project.root.path(),
            name,
            &[("module.jai", "A :: 1;\n"), ("jacket.toml", &manifest)],
        );

        origin.tag("v1.0.0");
        origin
    }
}

fn ok(run: &Run) {
    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

/// A recipe with no address for the releases it does not list, as SQLite's, has only those it lists.
#[test]
fn a_range_chooses_among_the_versions_a_recipe_can_fetch() {
    let world = World::new();
    let hash = world.hash("small-1.0.0.tar.gz");
    let url = format!(
        "url = \"{}/small-{{version}}.tar.gz\"\n",
        world.server.address
    );
    let own = format!("{}/small-1.0.0.tar.gz", world.server.address);

    world.recipe(
        "small",
        &[
            (&url, ""),
            (
                &format!("\"1.0.0\" = \"{hash}\""),
                &format!("\"1.0.0\" = {{ sha256 = \"{hash}\", url = \"{own}\" }}"),
            ),
        ],
    );
    let run = world.jacket(&["dep", "add", "small@^2"]);

    assert_ne!(run.code, 0);
    assert!(
        run.err
            .contains("small: no version of its recipe satisfies `^2`; it has 1.0.0"),
        "{}",
        run.err
    );

    ok(&world.jacket(&["dep", "add", "small@^1"]));
    assert!(world.project.toml().contains("resolved = \"1.0.0\""));
}

#[test]
fn a_range_records_the_newest_release_and_the_hash_of_its_download() {
    let world = World::new();
    let run = world.jacket(&["dep", "add", "small@^1"]);

    ok(&run);
    let line = format!(
        "small = {{ bindings = \"small\", version = \"^1\", resolved = \"1.1.0\", sha256 = \"{}\" }}",
        world.hash("small-1.1.0.tar.gz")
    );

    assert!(
        world.project.toml().contains(&line),
        "{}",
        world.project.toml()
    );
    assert!(
        run.err.contains("not a version jacket has tested"),
        "{}",
        run.err
    );
    assert!(!world.project.dir.join(".gitmodules").exists());
    ok(&world.jacket(&["dep", "check"]));

    let list = world.jacket(&["dep", "list"]);

    ok(&list);
    assert!(list.out.contains("1.1.0"), "{}", list.out);
}

#[test]
fn a_tested_version_is_recorded_without_a_download() {
    let world = World::new();
    let run = world.jacket(&["dep", "add", "small@1.0.0"]);

    ok(&run);
    let toml = world.project.toml();

    assert!(toml.contains("version = \"=1.0.0\""), "{toml}");
    assert!(toml.contains(&world.hash("small-1.0.0.tar.gz")), "{toml}");
    assert!(world.server.asked().is_empty());
    assert!(!run.err.contains("tested"), "{}", run.err);
}

/// A recipe can list a commit that no tag names. Only a range that names it chooses it.
#[test]
fn a_listed_commit_is_a_version_that_no_other_range_chooses() {
    let world = World::new();
    let file = world.recipes.join("small.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let commit = "67a14bf4845963b35b67f857234ab3baf62260d9";
    let hash = "b".repeat(64);
    let entry = format!(
        "\"1.1.1-67a14bf4\" = {{ commit = \"{commit}\", sha256 = \"{hash}\" }}\n\n[bindings]"
    );

    std::fs::write(&file, text.replace("\n[bindings]", &entry)).unwrap();
    ok(&world.jacket(&["dep", "add", "small@^1"]));

    let toml = world.project.toml();

    assert!(toml.contains("resolved = \"1.1.0\""), "{toml}");
    ok(&world.jacket(&["dep", "remove", "small"]));
    ok(&world.jacket(&["dep", "add", "small@1.1.1-67a14bf4"]));

    let toml = world.project.toml();

    assert!(toml.contains("resolved = \"1.1.1-67a14bf4\""), "{toml}");
    assert!(toml.contains(&hash), "{toml}");
    ok(&world.jacket(&["dep", "check"]));
}

#[test]
fn an_entry_with_no_version_is_the_shipped_one_and_asks_nothing() {
    let world = World::new();

    ok(&world.jacket(&["dep", "add", "small"]));
    let toml = world.project.toml();

    assert!(toml.contains("small = { bindings = \"small\" }"), "{toml}");
    assert!(world.server.asked().is_empty());
    ok(&world.jacket(&["dep", "remove", "small"]));
    assert!(!world.project.toml().contains("small"));
}

#[test]
fn sync_fetches_only_the_libraries_that_are_imported() {
    let world = World::new();

    ok(&world.jacket(&["dep", "add", "other"]));
    std::fs::write(
        world.project.dir.join("part.jai"),
        "#import \"Extensions/Bindings/Small\";\n",
    )
    .unwrap();
    world.main("#load \"part.jai\";\nmain :: () {}\n");
    world.fetch();
    assert_eq!(world.server.asked(), ["/small-1.0.0.tar.gz"]);
}

/// A stdlib module that uses a library brings it: the program only imports the module.
#[test]
fn sync_follows_imports_into_stdlib_modules() {
    let world = World::new();
    let stdlib = world.project.root.path().join("stdlib");

    std::fs::create_dir_all(stdlib.join("Wrapper")).unwrap();
    std::fs::write(stdlib.join("Preload.jai"), "").unwrap();
    std::fs::write(
        stdlib.join("Wrapper/module.jai"),
        "#import \"Extensions/Bindings/Small\";\n",
    )
    .unwrap();
    world.main("#import \"Wrapper\";\nmain :: () {}\n");
    let dummy = world.project.root.path().join("not-a-generator");

    std::fs::write(&dummy, "").unwrap();
    world.jacket_with(
        &["dep", "sync"],
        &[
            ("JACKET_BINDGEN", dummy.to_str().unwrap()),
            ("JAIC_STDLIB", stdlib.to_str().unwrap()),
        ],
    );
    assert_eq!(world.server.asked(), ["/small-1.0.0.tar.gz"]);
}

/// The standard library comes with the declarations its modules import, so only a program that
/// imports or adds the library itself has it built.
#[test]
fn sync_leaves_a_stdlib_module_the_declarations_it_comes_with() {
    let world = World::new();
    let root = world.project.root.path().to_path_buf();
    let write = |path: &str, text: &str| {
        let path = root.join(path);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };

    write("stdlib/Preload.jai", "");
    write(
        "stdlib/Wrapper/module.jai",
        "using Bindings :: #import \"Extensions/Bindings/Small\";\n",
    );
    write(
        "bindings/any/Extensions/Bindings/Small/module.jai",
        "// small 1.0.0, written by jacket from its recipe. Do not edit.\n",
    );
    write("not-a-generator", "");
    let stdlib = root.join("stdlib");
    let dummy = root.join("not-a-generator");
    let sync = || {
        world.jacket_with(
            &["dep", "sync"],
            &[
                ("JACKET_BINDGEN", dummy.to_str().unwrap()),
                ("JAIC_STDLIB", stdlib.to_str().unwrap()),
            ],
        )
    };

    world.main("#import \"Wrapper\";\nmain :: () {}\n");
    ok(&sync());
    assert!(world.server.asked().is_empty());

    world.main("#import \"Wrapper\";\n#import \"Extensions/Bindings/Small\";\nmain :: () {}\n");
    sync();
    assert_eq!(world.server.asked(), ["/small-1.0.0.tar.gz"]);

    world.main("#import \"Wrapper\";\nmain :: () {}\n");
    ok(&world.jacket(&["dep", "add", "small@^1"]));
    sync();
    assert_eq!(
        world.server.asked(),
        ["/small-1.0.0.tar.gz", "/small-1.1.0.tar.gz"]
    );
}

/// `jacket init` makes `build.jai` the entry and has it add `main.jai`.
#[test]
fn sync_follows_the_files_a_build_script_adds() {
    // As `jacket init` writes it, and with a path only the compiler can work out, which leaves
    // every file of the project to be read.
    for added in ["\"main.jai\"", "tprint(\"%main.jai\", #filepath)"] {
        let world = World::new();

        std::fs::write(
            world.project.dir.join("jacket.toml"),
            "[project]\nentry = [\"build.jai\"]\n",
        )
        .unwrap();
        std::fs::write(
            world.project.dir.join("build.jai"),
            format!("#import \"Compiler\";\nbuild :: () {{\n    add_build_file({added}, -1);\n}}\n#run build();\n"),
        )
        .unwrap();
        world.main("#import \"Extensions/Bindings/Small\";\nmain :: () {}\n");
        world.fetch();
        assert_eq!(world.server.asked(), ["/small-1.0.0.tar.gz"], "{added}");
    }
}

/// A workspace of one member, `app`, whose `jacket.toml` has `member` as its dependencies.
fn workspace(world: &World, root: &str, member: &str) {
    let app = world.project.dir.join("app");

    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(
        world.project.dir.join("jacket.toml"),
        format!("[workspace]\nmembers = [\"app\"]\n\n[resolver]\nmin-release-age = \"0\"\n{root}"),
    )
    .unwrap();
    std::fs::write(
        app.join("jacket.toml"),
        format!("[package]\nname = \"app\"\n\n[dependencies]\n{member}"),
    )
    .unwrap();
    std::fs::write(
        app.join("main.jai"),
        "#import \"Extensions/Bindings/Small\";\nmain :: () {}\n",
    )
    .unwrap();
}

#[test]
fn a_workspace_members_own_library_entry_is_solved() {
    let world = World::new();

    workspace(
        &world,
        "",
        "small = { bindings = \"small\", version = \"^1\" }\n",
    );
    let run = world.fetch();
    let toml = world.project.toml();

    assert!(
        toml.contains("small = { bindings = \"small\", version = \"=1.1.0\", resolved = \"1.1.0\""),
        "{toml}\n{}",
        run.err
    );
    assert_eq!(world.server.asked().last().unwrap(), "/small-1.1.0.tar.gz");
    // The member still loads beside the entry `dep` wrote for the workspace.
    ok(&world.jacket(&["dep", "check"]));
    ok(&world.jacket(&["dep", "list"]));
}

#[test]
fn a_workspace_members_narrowed_range_moves_the_shared_version() {
    let world = World::new();

    workspace(
        &world,
        "\n[workspace.dependencies]\nsmall = { bindings = \"small\", version = \"^1\" }\n",
        "small = { workspace = true, version = \"<1.1\" }\n",
    );
    let run = world.fetch();
    let toml = world.project.toml();

    assert!(
        toml.contains("version = \"^1\", resolved = \"1.0.0\""),
        "{toml}\n{}",
        run.err
    );
}

#[test]
fn a_later_fetch_must_match_the_record() {
    let world = World::new();

    ok(&world.jacket(&["dep", "add", "small@=1.1.0"]));
    let changed = archive(world.project.root.path(), "small", "1.1.0", 99);

    world
        .server
        .files
        .lock()
        .unwrap()
        .insert("/small-1.1.0.tar.gz".into(), changed);
    std::fs::remove_dir_all(world.project.root.path().join("cache")).unwrap();
    world.main("#import \"Extensions/Bindings/Small\";\n");
    let run = world.fetch();

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.contains(&world.hash("small-1.1.0.tar.gz")) || run.err.contains("sha256"),
        "{}",
        run.err
    );
}

#[test]
fn a_missing_generator_is_an_error_that_says_how_to_build_it() {
    let world = World::new();

    world.main("#import \"Extensions/Bindings/Small\";\n");
    // The generator is looked for beside jacket, and a checkout may hold one beside the jacket
    // the tests run, so this is a copy in a folder of its own.
    let alone = world
        .project
        .root
        .path()
        .join(format!("jacket{}", std::env::consts::EXE_SUFFIX));

    test_support::program::copy(env!("CARGO_BIN_EXE_jacket"), &alone);
    let stdlib = test_support::repo::stdlib();
    let run = world.project.program_env(
        &alone,
        &["dep", "sync"],
        &[
            ("JACKET_RECIPES", world.recipes.to_str().unwrap()),
            ("JAIC_STDLIB", stdlib.to_str().unwrap()),
        ],
    );

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains("build_generator.py"), "{}", run.err);
    assert!(world.server.asked().is_empty());
}

#[test]
fn a_packages_range_becomes_a_shared_entry_that_goes_with_it() {
    let world = World::new();
    let alpha = world.package("alpha", "^1");

    ok(&world.jacket(&["dep", "add", &format!("{}@^1", alpha.url())]));
    let toml = world.project.toml();

    assert!(
        toml.contains("small = { bindings = \"small\", version = \"=1.1.0\", resolved = \"1.1.0\""),
        "{toml}"
    );
    ok(&world.jacket(&["dep", "remove", "alpha"]));
    assert!(
        !world.project.toml().contains("small"),
        "{}",
        world.project.toml()
    );
}

#[test]
fn two_packages_that_need_different_versions_are_an_error_naming_both() {
    let world = World::new();
    let alpha = world.package("alpha", "^1");
    let beta = world.package("beta", "^2");

    ok(&world.jacket(&["dep", "add", &format!("{}@^1", alpha.url())]));
    let before = world.project.toml();
    let run = world.jacket(&["dep", "add", &format!("{}@^1", beta.url())]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.contains("alpha") && run.err.contains("beta") && run.err.contains("one version"),
        "{}",
        run.err
    );
    assert_eq!(world.project.toml(), before);
}

#[test]
fn update_moves_to_what_the_range_now_allows() {
    let world = World::new();

    ok(&world.jacket(&["dep", "add", "small@^1"]));
    let toml = world.project.toml().replace("\"^1\"", "\"^2\"");

    std::fs::write(world.project.dir.join("jacket.toml"), toml).unwrap();
    ok(&world.jacket(&["dep", "update"]));
    let toml = world.project.toml();

    assert!(toml.contains("resolved = \"2.0.0\""), "{toml}");
    assert!(toml.contains(&world.hash("small-2.0.0.tar.gz")), "{toml}");
}

#[test]
fn search_lists_the_recipes_and_their_tested_versions() {
    let world = World::new();
    let run = world.jacket(&["dep", "search", "smal"]);

    ok(&run);
    assert!(
        run.out.contains("Extensions/Bindings/Small") && run.out.contains("1.0.0"),
        "{}",
        run.out
    );
    assert!(!run.out.contains("Bindings/Other"), "{}", run.out);
}

/// `jacket` with the compiler of this build beside it.
fn compiler(world: &World, args: &[&str]) -> Run {
    let _ = toolchain::paired_jaic(Path::new(env!("CARGO_BIN_EXE_jacket")));

    world.jacket(args)
}

#[test]
fn a_build_that_reaches_an_unbuilt_library_names_the_command() {
    let world = World::new();

    world.main("#import \"Extensions/Bindings/Small\";\nmain :: () {}\n");
    let run = compiler(&world, &["check", "main.jai"]);

    assert_ne!(run.code, 0);
    assert!(
        format!("{}{}", run.out, run.err).contains("jacket dep sync"),
        "{}{}",
        run.out,
        run.err
    );
}

/// A program in no project: `dep sync <file>` fetches what that file imports, and nothing else.
#[test]
fn a_single_file_is_synced_with_no_project() {
    let world = World::new();
    let dir = world.project.root.path().join("single");
    let file = dir.join("one.jai");
    let dummy = world.project.root.path().join("not-a-generator");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&dummy, "").unwrap();
    std::fs::write(
        &file,
        "#import \"Extensions/Bindings/Small\";\nmain :: () {}\n",
    )
    .unwrap();
    let run = world.jacket_with(
        &["dep", "sync", file.to_str().unwrap()],
        &[("JACKET_BINDGEN", dummy.to_str().unwrap())],
    );

    assert_eq!(
        world.server.asked(),
        ["/small-1.0.0.tar.gz"],
        "{}{}",
        run.out,
        run.err
    );
    assert!(!dir.join("jacket.toml").exists());
}

/// Everything the asked targets lack is said at once, not one per run.
#[cfg(not(target_os = "macos"))]
#[test]
fn every_missing_tool_is_listed_together() {
    let world = World::new();
    let recipe = world.recipes.join("small.toml");
    let text = std::fs::read_to_string(&recipe).unwrap();
    let dummy = world.project.root.path().join("not-a-generator");

    std::fs::write(
        &recipe,
        text.replace(
            "default = \"1.0.0\"\n",
            "default = \"1.0.0\"\nsystems = [\"android\", \"ios\"]\n",
        ),
    )
    .unwrap();
    std::fs::write(&dummy, "").unwrap();
    world.main("#import \"Extensions/Bindings/Small\";\nmain :: () {}\n");
    let run = world.jacket_with(
        &["dep", "sync", "--target", "android", "--target", "ios"],
        &[
            ("JACKET_BINDGEN", dummy.to_str().unwrap()),
            ("ANDROID_NDK_HOME", ""),
            ("ANDROID_NDK_ROOT", ""),
        ],
    );
    let said = format!("{}{}", run.out, run.err);

    assert_ne!(run.code, 0);
    assert!(
        said.contains("Android NDK") && said.contains("developer.android.com/ndk/downloads"),
        "{said}"
    );
    assert!(
        said.contains("also missing") && said.contains("developer.apple.com/xcode"),
        "{said}"
    );
}

#[test]
fn a_recipe_of_a_folder_finds_the_helpers_beside_it() {
    let world = World::new();
    let file = world.recipes.join("small.toml");
    let text = std::fs::read_to_string(&file)
        .unwrap()
        .replace("[bindings]", "[bindings]\nhelpers = [\"extra.jai\"]");

    std::fs::write(&file, text).unwrap();
    std::fs::write(world.recipes.join("extra.jai"), "EXTRA :: 1;\n").unwrap();
    ok(&world.jacket(&["dep", "add", "small@=1.1.0"]));
}

/// The library another one's recipe needs gets an entry with it, which stays when that one goes: the program may import
/// it by itself.
#[test]
fn a_library_comes_with_the_ones_its_recipe_needs() {
    let world = World::new();
    let small = "small = { bindings = \"small\" }";

    world.dependent();
    let run = world.jacket(&["dep", "add", "other"]);

    ok(&run);
    assert!(
        run.out.contains("needed") && run.out.contains("by other"),
        "{}",
        run.out
    );
    assert!(
        world.project.toml().contains(small),
        "{}",
        world.project.toml()
    );

    let run = world.jacket(&["dep", "remove", "small"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains("small is needed by other"), "{}", run.err);

    let run = world.jacket(&["dep", "remove", "other"]);

    ok(&run);
    assert!(
        run.out.contains("no library needs small now"),
        "{}",
        run.out
    );
    assert!(
        world.project.toml().contains(small),
        "{}",
        world.project.toml()
    );
    ok(&world.jacket(&["dep", "remove", "small"]));
}

/// When only a package leads to it, it goes with the package, as what the package asks for does.
#[test]
fn a_library_a_packages_library_needs_goes_with_the_package() {
    let world = World::new();

    world.dependent();
    let alpha = Origin::new(
        world.project.root.path(),
        "alpha",
        &[
            ("module.jai", "A :: 1;\n"),
            (
                "jacket.toml",
                "[dependencies]\nother = { bindings = \"other\", version = \"=1.0.0\" }\n",
            ),
        ],
    );

    alpha.tag("v1.0.0");
    ok(&world.jacket(&["dep", "add", &format!("{}@^1", alpha.url())]));
    let toml = world.project.toml();

    assert!(
        toml.contains("small = { bindings = \"small\", shared = true"),
        "{toml}"
    );
    ok(&world.jacket(&["dep", "remove", "alpha"]));
    let toml = world.project.toml();

    assert!(!toml.contains("small") && !toml.contains("other"), "{toml}");
}

/// The entry of a needed library has the newest version the recipe lists when the shipped one is out of the range.
#[test]
fn a_needed_library_is_a_listed_version_in_the_range() {
    let world = World::new();

    world.dependent();
    let hash = world.hash("small-1.1.0.tar.gz");

    world.source(
        "small",
        &[],
        &[(
            "[bindings]",
            &format!("\"1.1.0\" = \"{hash}\"\n\n[bindings]"),
        )],
    );
    world.source("other", &[], &[("small = \">=1\"", "small = \">=1.1\"")]);
    ok(&world.jacket(&["dep", "add", "other"]));
    let toml = world.project.toml();

    assert!(
        toml.contains("version = \">=1.1\", resolved = \"1.1.0\""),
        "{toml}"
    );

    // An entry pinned outside the range.
    let world = World::new();

    world.dependent();
    world.source("other", &[], &[("small = \">=1\"", "small = \">=1.1\"")]);
    ok(&world.jacket(&["dep", "add", "small@=1.0.0"]));
    let before = world.project.toml();
    let run = world.jacket(&["dep", "add", "other"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.contains("the other recipe needs >=1.1") && run.err.contains("asks for =1.0.0"),
        "{}",
        run.err
    );
    assert_eq!(world.project.toml(), before);
}

#[test]
fn two_recipes_whose_ranges_share_no_version_are_an_error_naming_both() {
    let world = World::new();

    world.dependent();
    let other = std::fs::read_to_string(world.recipes.join("other.toml")).unwrap();

    std::fs::write(
        world.recipes.join("third.toml"),
        other
            .replace("module = \"Other\"", "module = \"Third\"")
            .replace("small = \">=1\"", "small = \"^2\""),
    )
    .unwrap();
    world.source("other", &[], &[("small = \">=1\"", "small = \"^1\"")]);
    ok(&world.jacket(&["dep", "add", "other"]));
    let before = world.project.toml();
    let run = world.jacket(&["dep", "add", "third"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.contains("the other recipe needs ^1")
            && run.err.contains("the third recipe needs ^2"),
        "{}",
        run.err
    );
    assert_eq!(world.project.toml(), before);
}

#[test]
fn a_needed_library_that_does_not_build_for_the_system_is_an_error_naming_both() {
    let world = World::new();
    let elsewhere = if cfg!(windows) {
        "linux"
    } else {
        "windows"
    };

    world.dependent();
    world.source(
        "small",
        &[],
        &[(
            "module = \"Small\"",
            &format!("module = \"Small\"\nsystems = [\"{elsewhere}\"]"),
        )],
    );
    world.main("#import \"Extensions/Bindings/Other\";\n");
    let run = world.fetch();

    assert_ne!(run.code, 0);
    assert!(
        run.err.contains("the small recipe does not build for")
            && run.err.contains("the other recipe needs small"),
        "{}",
        run.err
    );
}

/// Another target's declarations need its headers alone: nothing is compiled, and the recipe need
/// not build a library for that system.
#[test]
fn the_declarations_of_another_target_are_written_without_compiling() {
    let world = World::new();

    world.recipe(
        "small",
        &[("description", "systems = [\"linux\"]\ndescription")],
    );
    let out = world.project.root.path().join("filled");

    ok(&world.jacket(&[
        "dep",
        "fill",
        "small",
        "--declarations",
        "wasm32-unknown-unknown",
        "--out",
        out.to_str().unwrap(),
    ]));

    let module = out.join("wasm-wasm32/Extensions/Bindings/Small");

    assert!(module.join("declarations.jai").is_file());
    assert!(!module.join("libsmall.a").exists());
}

/// The file `name` somewhere below `folder`.
fn find(folder: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .find_map(|entry| match entry.path() {
            path if path.is_dir() => find(&path, name),
            path => (entry.file_name() == name).then_some(path),
        })
}

#[test]
fn removing_a_library_written_as_its_own_table_says_it_cannot() {
    let world = World::new();

    ok(&world.jacket(&["dep", "add", "small"]));
    let toml = world.project.toml().replace(
        "small = { bindings = \"small\" }",
        "[dependencies.small]\nbindings = \"small\"",
    );

    std::fs::write(world.project.dir.join("jacket.toml"), &toml).unwrap();
    let run = world.jacket(&["dep", "remove", "small"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert_eq!(world.project.toml(), toml);
}

#[test]
fn a_recipe_cannot_take_a_folder_outside_its_archive() {
    let world = World::new();
    let mine = world.project.root.path().join("mine");

    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join("keep.txt"), "keep\n").unwrap();
    let file = world.recipes.join("small.toml");
    let text = std::fs::read_to_string(&file).unwrap().replace(
        "root = \"small-{version}\"",
        &format!("root = '{}'", mine.display()),
    );

    std::fs::write(&file, text).unwrap();
    ok(&world.jacket(&["dep", "add", "small"]));
    world.main("#import \"Extensions/Bindings/Small\";\nmain :: () {}\n");
    let run = world.fetch();

    assert!(run.err.contains("outside"), "{}{}", run.out, run.err);
    assert!(mine.join("keep.txt").is_file());
}
