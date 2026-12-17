use super::*;

fn fixture(name: &str, files: &[(&str, &str)]) -> PathBuf {
    // Nested so the linter's search two folders up never reaches the shared temporary folder.
    let base = std::env::temp_dir().join(format!("jaic-project-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("outer").join("root");

    for (path, text) in files {
        let path = dir.join(path);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    DiskFs.key(&dir)
}

#[test]
fn base_and_entries() {
    let folders = [PathBuf::from("/w"), PathBuf::from("/w/inner")];

    assert_eq!(
        project_base(None, &folders, Path::new("/w/inner/a.jai")),
        Some(PathBuf::from("/w/inner"))
    );
    assert_eq!(
        project_base(Some(Path::new("/w/p")), &folders, Path::new("/w/p/a.jai")),
        Some(PathBuf::from("/w/p"))
    );
    assert_eq!(project_base(None, &folders, Path::new("/x/a.jai")), None);
}

#[test]
fn directives_with_flags_and_targets() {
    let text = "#import \"Basic\"; B :: #import,file \"b.jai\"; #load \"x/../y.jai\"; #import,string \"x :: 1;\"; #import,dir \"d\";";
    let found = directive_links(Path::new("/p/a.jai"), text);

    assert_eq!(found.len(), 4);
    assert!(
        matches!(&found[0].source, LinkSource::Import(ImportSource::Module(n)) if &**n == "Basic")
    );
    assert_eq!(found[0].target, None);
    assert!(
        matches!(&found[1].source, LinkSource::Import(ImportSource::File(n)) if &**n == "b.jai")
    );
    assert_eq!(found[1].target.as_deref(), Some(Path::new("/p/b.jai")));
    assert!(matches!(&found[2].source, LinkSource::Load(p) if p == "x/../y.jai"));
    assert_eq!(found[2].target.as_deref(), Some(Path::new("/p/y.jai")));
    assert_eq!(&text[found[2].string.clone()], "\"x/../y.jai\"");
    assert!(text[found[2].directive.clone()].starts_with("#load"));
    assert_eq!(found[3].target.as_deref(), Some(Path::new("/p/d")));
    assert!(directive_links(Path::new("/p/a.jai"), "\"unterminated").is_empty());
}

#[test]
fn directives_with_the_string_in_parentheses() {
    let text = "#import(\"Basic\"); #load(\"a/b.jai\"); #import,file(\"c.jai\");";
    let found = directive_links(Path::new("/p/a.jai"), text);

    assert_eq!(found.len(), 3);
    assert!(
        matches!(&found[0].source, LinkSource::Import(ImportSource::Module(n)) if &**n == "Basic")
    );
    assert!(matches!(&found[1].source, LinkSource::Load(p) if p == "a/b.jai"));
    assert_eq!(found[1].target.as_deref(), Some(Path::new("/p/a/b.jai")));
    assert_eq!(&text[found[1].string.clone()], "\"a/b.jai\"");
    assert_eq!(found[2].target.as_deref(), Some(Path::new("/p/c.jai")));
}

#[test]
fn closure_follows_loads_and_cycles() {
    let dir = fixture(
        "closure",
        &[
            ("main.jai", "#load \"a.jai\"; #load \"gone.jai\";"),
            ("a.jai", "#load \"sub/b.jai\";"),
            ("sub/b.jai", "#load \"../main.jai\";"),
            ("other.jai", ""),
        ],
    );
    let main = dir.join("main.jai");
    let closure = load_closure(&DiskFs, &main, 100);
    let names: Vec<_> = closure
        .iter()
        .map(|p| crate::paths::slashed(p.strip_prefix(&dir).unwrap()))
        .collect();

    assert_eq!(names, ["a.jai", "main.jai", "sub/b.jai"]);
    // A cycle loads the root back; without one, the root is not among what it reaches.
    assert!(reachable_loads(&DiskFs, &main, 100).contains(&main));
    let a = dir.join("a.jai");

    assert!(!reachable_loads(&DiskFs, &dir.join("other.jai"), 100).contains(&a));
    // The limit counts the root.
    assert_eq!(load_closure(&DiskFs, &main, 2).len(), 2);
}

#[test]
fn a_shared_part_outside_its_module_folder_lints_as_that_module() {
    let dir = fixture(
        "loading-module",
        &[
            ("Tool/module.jai", "#load \"../internal/tool/part.jai\";"),
            ("Other/module.jai", ""),
            ("internal/tool/part.jai", "part :: () {}"),
            ("internal/tool/orphan.jai", ""),
        ],
    );
    let options = RootOptions::linter(vec![dir.clone()]);
    let mut cache = LoadCache::default();
    let root = |file: &str, cache: &mut LoadCache| {
        resolve_root(&DiskFs, &DiskFs.key(&dir.join(file)), &options, cache)
    };

    assert!(matches!(
        root("internal/tool/part.jai", &mut cache),
        Root::Module { name, .. } if name == "Tool"
    ));
    // Nothing loads it, so it stays a module of its own.
    assert!(matches!(
        root("internal/tool/orphan.jai", &mut cache),
        Root::Module { name, .. } if name == "internal/tool/orphan"
    ));
}

#[test]
fn a_librarys_test_program_lints_as_a_program_with_its_own_modules_folder() {
    let dir = fixture(
        "library-test-program",
        &[
            ("Lib/module.jai", ""),
            ("Lib/tests/unit.jai", "#import \"Lib\";"),
            (
                "Lib/tests/group/golden.jai",
                "#import \"Helper\";\n\n//= stdout\n",
            ),
            ("Lib/tests/group/modules/Helper/module.jai", ""),
            ("Lib/tests/group/part.jai", ""),
        ],
    );
    let options = RootOptions::linter(vec![dir.clone()]);
    let mut cache = LoadCache::default();
    let mut root = |path: &str| resolve_root(&DiskFs, &dir.join(path), &options, &mut cache);

    assert_eq!(
        root("Lib/tests/unit.jai"),
        Root::Program(dir.join("Lib/tests/unit.jai"))
    );
    let golden = root("Lib/tests/group/golden.jai");

    assert_eq!(
        golden,
        Root::Program(dir.join("Lib/tests/group/golden.jai"))
    );
    assert_eq!(golden.main_dir(), dir.join("Lib/tests/group"));
    // A module beside the tests stays a module.
    assert!(matches!(
        root("Lib/tests/group/modules/Helper/module.jai"),
        Root::Module { name, .. } if name == "Helper"
    ));
}

#[test]
fn program_parameters_are_the_second_import_list() {
    assert!(sets_program_parameters("#import \"M\"()(A = true);"));
    assert!(sets_program_parameters(
        "X :: #import,file \"m.jai\"(f(1))(A = f(2));"
    ));
    assert!(!sets_program_parameters("#import \"M\"(A = true);"));
    assert!(!sets_program_parameters("#import \"M\"()();"));
    assert!(!sets_program_parameters("#import \"M\"; f :: () {}"));
}

#[test]
fn linter_roots() {
    let dir = fixture(
        "linter",
        &[
            ("prog/main.jai", "#load \"a.jai\";"),
            ("prog/a.jai", "#load \"deep/b.jai\";"),
            ("prog/deep/b.jai", ""),
            ("prog/alone.jai", ""),
            ("mods/Thing/module.jai", "#load \"part.jai\";"),
            ("mods/Thing/part.jai", ""),
            ("mods/Flat.jai", ""),
        ],
    );
    let options = RootOptions::linter(vec![dir.join("mods")]);
    let mut cache = LoadCache::default();
    let mut root = |path: &str| resolve_root(&DiskFs, &dir.join(path), &options, &mut cache);

    assert_eq!(
        root("prog/deep/b.jai"),
        Root::Program(dir.join("prog/main.jai"))
    );
    assert_eq!(root("prog/a.jai"), Root::Program(dir.join("prog/main.jai")));
    assert_eq!(
        root("prog/alone.jai"),
        Root::Program(dir.join("prog/alone.jai"))
    );
    assert_eq!(
        root("mods/Thing/part.jai"),
        Root::Module {
            entry: dir.join("mods/Thing/module.jai"),
            name: "Thing".into(),
            dir: dir.join("mods"),
        }
    );
    assert!(matches!(root("mods/Flat.jai"), Root::Module { name, .. } if name == "Flat"));
}

/// Where the linter and the language server are meant to agree, they do; the tie-break is
/// the option that makes them differ.
#[test]
fn linter_and_language_server_agree_on_the_same_tree() {
    let dir = fixture(
        "agree",
        &[
            ("main.jai", "#load \"a.jai\";"),
            ("a.jai", "#load \"deep/b.jai\";"),
            ("deep/b.jai", ""),
            ("lone.jai", ""),
            ("Thing/module.jai", "#load \"part.jai\";"),
            ("Thing/part.jai", ""),
        ],
    );
    let linter = RootOptions::linter(Vec::new());
    let server = RootOptions::language_server(Some(dir.clone()));

    for file in [
        "deep/b.jai",
        "a.jai",
        "main.jai",
        "lone.jai",
        "Thing/part.jai",
    ] {
        let file = dir.join(file);
        let by_linter = resolve_root(&DiskFs, &file, &linter, &mut LoadCache::default());
        let by_server = resolve_root(&DiskFs, &file, &server, &mut LoadCache::default());

        assert_eq!(by_linter.path(), by_server.path(), "{}", file.display());
    }
}

#[test]
fn tie_breaks_differ_when_loaders_disagree() {
    // `sub/leaf.jai` is loaded by `sub/zeta.jai` and by `top.jai`, neither of which loads
    // the other. The linter's rule takes the nearest-first, first-by-path outermost loader;
    // the language server's takes the shallowest.
    let dir = fixture(
        "tie",
        &[
            ("top.jai", "#load \"sub/leaf.jai\";"),
            ("sub/zeta.jai", "#load \"leaf.jai\";"),
            ("sub/leaf.jai", ""),
        ],
    );
    let leaf = dir.join("sub/leaf.jai");
    let resolve =
        |options: &RootOptions| resolve_root(&DiskFs, &leaf, options, &mut LoadCache::default());
    let linter = RootOptions::linter(Vec::new());
    let server = RootOptions::language_server(Some(dir.clone()));

    assert_eq!(resolve(&linter), Root::Program(dir.join("sub/zeta.jai")));
    assert_eq!(resolve(&server), Root::Program(dir.join("top.jai")));
    // The tie-break is an option of its own, whichever search finds the loaders.
    let mut mixed = server.clone();

    mixed.tie_break = TieBreak::Outermost;
    assert_eq!(resolve(&mixed), Root::Program(dir.join("sub/zeta.jai")));
    let mut mixed = linter.clone();

    mixed.tie_break = TieBreak::ModuleFirstShallowest;
    assert_eq!(resolve(&mixed), Root::Program(dir.join("top.jai")));
}

/// Counts how often each file's `#load`s are asked for.
struct CountingFs {
    edges: std::cell::RefCell<BTreeMap<PathBuf, usize>>,
    files: usize,
}

impl ProjectFs for CountingFs {
    fn read(&self, _: &Path) -> Option<String> {
        None
    }

    fn is_file(&self, _: &Path) -> bool {
        true
    }

    fn is_dir(&self, _: &Path) -> bool {
        false
    }

    fn list_dir(&self, _: &Path) -> Vec<(String, bool)> {
        Vec::new()
    }

    /// `f<n>` loads `f<n+1>`: one long chain.
    fn edges(&self, file: &Path) -> Vec<PathBuf> {
        *self
            .edges
            .borrow_mut()
            .entry(file.to_path_buf())
            .or_default() += 1;
        let n: usize = file.to_str().unwrap()[1..].parse().unwrap();

        if n + 1 < self.files {
            vec![PathBuf::from(format!("f{}", n + 1))]
        } else {
            Vec::new()
        }
    }
}

#[test]
fn many_roots_reaching_the_same_files_read_each_file_once() {
    let fs = CountingFs {
        edges: std::cell::RefCell::default(),
        files: 200,
    };
    let roots: Vec<PathBuf> = (0..200).map(|n| PathBuf::from(format!("f{n}"))).collect();
    let loaded = reachable_from_any(&fs, roots.iter().map(PathBuf::as_path), usize::MAX);

    // Every file but the first is loaded by another.
    assert_eq!(loaded.len(), 199);
    assert!(!loaded.contains(Path::new("f0")));
    assert!(fs.edges.borrow().values().all(|&n| n == 1));
}

#[test]
fn a_library_inside_the_standard_library_does_not_hide_its_siblings_base_modules() {
    // `stdlib/File` and `stdlib/Extensions/File`: the tests of `stdlib/Extensions/Postgres` that
    // write `#import "File"` mean the first, as the tests of any library inside the standard
    // library do, so the library's own folder is not searched ahead of the standard library.
    let stdlib = fixture(
        "library-in-stdlib",
        &[
            ("stdlib/prelude/module.jai", ""),
            ("stdlib/File/module.jai", ""),
            ("stdlib/Extensions/File/module.jai", ""),
            ("stdlib/Extensions/Postgres/module.jai", ""),
            ("stdlib/Extensions/Postgres/tests/conformance/psql.jai", ""),
            ("outside/Lib/module.jai", ""),
            ("outside/Lib/tests/check.jai", ""),
        ],
    );
    let root = stdlib.clone();
    let stdlib = stdlib.join("stdlib");
    let inside = ProgramInputs::for_file(
        &crate::sema::NativeFs,
        &stdlib.join("Extensions/Postgres/tests/conformance/psql.jai"),
        &stdlib,
    );
    let outside = ProgramInputs::for_file(
        &crate::sema::NativeFs,
        &root.join("outside/Lib/tests/check.jai"),
        &stdlib,
    );

    assert!(inside.extra.is_empty(), "{:?}", inside.extra);
    assert_eq!(outside.extra, [root.join("outside")]);
}
