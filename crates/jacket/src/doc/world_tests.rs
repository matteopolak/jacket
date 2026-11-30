use super::*;

fn fixture(root: &Path) -> (PathBuf, PathBuf) {
    let repo = root.join("world/example.org/someone/library");
    let project = root.join("app");

    for (tag, text) in [("v1.0.0", "one"), ("v1.1.0", "two")] {
        std::fs::create_dir_all(repo.join(tag)).unwrap();
        std::fs::write(repo.join(tag).join("module.jai"), text).unwrap();
    }

    std::fs::write(repo.join("releases"), "v1.0.0 10d\nv1.1.0 5h\n").unwrap();
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("jacket.toml"), "[project]\n").unwrap();
    (root.join("world"), project)
}

fn get(base: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(base.strip_prefix("http://").unwrap()).unwrap();
    let mut text = String::new();

    write!(stream, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    stream.read_to_string(&mut text).unwrap();
    text
}

#[test]
fn a_world_has_a_tagged_commit_per_release_and_a_project_that_is_a_repository() {
    let root = test_support::TempDir::new("doc-world");
    let (world, project) = fixture(&root);
    let open = World::open(&world, &project).unwrap();
    let (url, bare) = &open.rewrites[0];
    let tags = Command::new("git")
        .args(["-C", &bare.display().to_string(), "tag", "--list"])
        .output()
        .unwrap();

    assert_eq!(url, "https://example.org/someone/library");
    assert_eq!(String::from_utf8_lossy(&tags.stdout), "v1.0.0\nv1.1.0\n");
    assert!(open.project().join(".git").exists());
    assert!(open.project().join("jacket.toml").is_file());
    assert!(!project.join(".git").exists(), "the original is left alone");
}

#[test]
fn commit_ids_do_not_depend_on_the_machine_or_the_day() {
    let root = test_support::TempDir::new("doc-world-ids");
    let (world, project) = fixture(&root);
    let id = |open: &World| {
        let out = Command::new("git")
            .args([
                "-C",
                &open.rewrites[0].1.display().to_string(),
                "rev-parse",
                "v1.1.0",
            ])
            .output()
            .unwrap();

        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let (a, b) = (
        id(&World::open(&world, &project).unwrap()),
        id(&World::open(&world, &project).unwrap()),
    );

    assert_eq!(a, b);
    // Fixed once: a change here changes every commit id the guides show.
    assert_eq!(a.len(), 40);
}

#[test]
fn releases_are_published_their_age_before_the_request() {
    let root = test_support::TempDir::new("doc-world-times");
    let (world, project) = fixture(&root);
    let open = World::open(&world, &project).unwrap();
    let body = get(&open.base, "/repos/someone/library/releases?per_page=100");
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let list: serde_json::Value =
        serde_json::from_str(body.split_once("\r\n\r\n").unwrap().1).unwrap();
    let time = |i: usize| {
        crate::dep::policy::parse_time(list[i]["published_at"].as_str().unwrap()).unwrap()
    };

    assert!(body.starts_with("HTTP/1.1 200"), "{body}");
    assert_eq!(list[0]["tag_name"], "v1.1.0");
    assert!((before - 5 * 3600 - time(0)).abs() < 60);
    assert!((before - 10 * 86_400 - time(1)).abs() < 60);
    assert!(get(&open.base, "/repos/nobody/none/releases").starts_with("HTTP/1.1 404"));
}

#[test]
fn the_environment_sends_git_and_jacket_to_the_world() {
    let root = test_support::TempDir::new("doc-world-env");
    let (world, project) = fixture(&root);
    let open = World::open(&world, &project).unwrap();
    let env: BTreeMap<_, _> = open.env().into_iter().collect();

    assert_eq!(env["JACKET_FORGE_API"], open.base);
    assert_eq!(env["GIT_CONFIG_COUNT"], "2");
    assert_eq!(
        env["GIT_CONFIG_VALUE_1"],
        "https://example.org/someone/library"
    );
    assert!(env["GIT_CONFIG_KEY_1"].ends_with(".git.insteadOf"));
}

#[test]
fn a_world_is_removed_when_dropped() {
    let root = test_support::TempDir::new("doc-world-drop");
    let (world, project) = fixture(&root);
    let open = World::open(&world, &project).unwrap();
    let folder = open.root.clone();

    assert!(folder.is_dir());
    drop(open);
    assert!(!folder.exists());
}

#[test]
fn a_releases_line_without_an_age_is_an_error() {
    let root = test_support::TempDir::new("doc-world-bad");
    let (world, project) = fixture(&root);

    std::fs::write(
        world.join("example.org/someone/library/releases"),
        "v1.0.0\n",
    )
    .unwrap();
    let err = World::open(&world, &project).err().unwrap();

    assert!(err.contains("is not a tag and an age"), "{err}");
}
