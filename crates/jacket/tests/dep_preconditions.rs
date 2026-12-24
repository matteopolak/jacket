//! What `jacket dep` does when git is missing or a remote cannot be read: it stops before
//! changing anything and says what to do.
use dep_support::{Origin, Project};

use crate::dep_support;

const MODULE: &[(&str, &str)] = &[("module.jai", "answer :: 42;\n")];

#[test]
fn a_machine_without_git_stops_with_how_to_install_it() {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");
    let nowhere = project.root.join("nowhere");

    std::fs::create_dir_all(&nowhere).unwrap();
    let before = project.toml();

    for args in [&["dep", "sync"][..], &["dep", "add", "a/b@v1"]] {
        let run = project.jacket_env(args, &[("PATH", nowhere.to_str().unwrap())]);

        assert_eq!(run.code, 2, "{}{}", run.out, run.err);
        assert!(
            run.err
                .starts_with("error: `git` is not installed, and `jacket dep` needs it\nnote: "),
            "{}",
            run.err
        );
        assert!(
            run.err.contains("install") || run.err.contains("git-scm.com"),
            "{}",
            run.err
        );
        assert!(!run.err.contains("could not run"), "{}", run.err);
    }

    assert_eq!(project.toml(), before);
    assert!(!project.dir.join("modules").exists());
}

#[test]
fn an_unreachable_remote_names_the_address_and_changes_nothing() {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");
    let before = project.toml();
    let url = "http://127.0.0.1:1/someone/lib.git";
    let run = project.jacket(&["dep", "add", &format!("{url}@v1")]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.starts_with("error: could not reach "),
        "{}",
        run.err
    );
    assert!(run.err.contains(url), "{}", run.err);
    assert!(run.err.contains("note: check the address"), "{}", run.err);
    assert_eq!(project.toml(), before);
    assert!(!project.dir.join("modules").exists());
    assert_eq!(project.commit_count(), 1);
}

#[test]
fn a_release_age_policy_without_curl_stops_with_how_to_install_it() {
    // The folder holding only git is made with a symbolic link, which Windows hosts do not
    // create without a privilege.
    if cfg!(windows) {
        test_support::toolchain::skip("a folder holding only git needs symbolic links");
        return;
    }

    let project =
        Project::new("[project]\nentry = [\"main.jai\"]\n\n[resolver]\nmin-release-age = \"3d\"\n");
    // A folder with git and nothing else, so only curl is missing.
    let only_git = project.root.join("only-git");

    std::fs::create_dir_all(&only_git).unwrap();
    #[cfg(unix)]
    {
        let git = std::process::Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        let git_path = String::from_utf8_lossy(&git.stdout).trim().to_owned();

        std::os::unix::fs::symlink(git_path, only_git.join("git")).unwrap();
    }
    let before = project.toml();
    let run = project.jacket_env(
        &["dep", "add", "a/b@v1"],
        &[("PATH", only_git.to_str().unwrap())],
    );

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err
            .starts_with("error: `curl` is not installed, and `jacket dep` needs it\nnote: "),
        "{}",
        run.err
    );
    assert_eq!(project.toml(), before);
    // Without a policy, curl is not needed to get as far as the remote.
    let plain = Project::waived("[project]\nentry = [\"main.jai\"]\n");
    let run = plain.jacket_env(&["dep", "sync"], &[("PATH", only_git.to_str().unwrap())]);

    assert!(!run.err.contains("curl"), "{}", run.err);
}

fn released() -> (Project, dep_support::Origin) {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");
    let origin = dep_support::Origin::new(
        &project.root,
        "jaison",
        &[("module.jai", "answer :: 42;\n")],
    );

    origin.release("v1.0.0", &[]);
    (project, origin)
}

fn added() -> (Project, dep_support::Origin) {
    let (project, origin) = released();
    let run = project.jacket(&["dep", "add", &format!("{}@v1.0.0", origin.url())]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    (project, origin)
}

#[test]
fn a_replaced_copy_is_not_touched_when_the_remote_cannot_be_read() {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");

    std::fs::create_dir_all(project.dir.join("modules/lib")).unwrap();
    std::fs::write(project.dir.join("modules/lib/module.jai"), "old :: 1;\n").unwrap();
    dep_support::git(&project.dir, &["add", "-A"]);
    dep_support::git(&project.dir, &["commit", "-q", "-m", "vendored"]);
    let run = project.jacket(&[
        "dep",
        "add",
        "http://127.0.0.1:1/someone/lib.git@v1",
        "--name",
        "lib",
    ]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains("could not reach"), "{}", run.err);
    assert!(project.dir.join("modules/lib/module.jai").is_file());
    assert_eq!(
        dep_support::git(&project.dir, &["status", "--porcelain"]),
        ""
    );
}

#[test]
fn an_add_that_fails_after_the_clone_leaves_no_submodule_behind() {
    if dep_support::cannot_deny_writes() {
        return;
    }

    let (project, origin) = released();
    let file = project.dir.join("jacket.toml");
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();

    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions).unwrap();
    let run = project.jacket(&["dep", "add", &format!("{}@v1.0.0", origin.url())]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains("could not write"), "{}", run.err);
    assert_eq!(dep_support::git(&project.dir, &["submodule", "status"]), "");
    assert!(!project.dir.join(".gitmodules").exists());
    assert!(!project.dir.join("modules/jaison").exists());
    assert!(!project.dir.join(".git/modules/modules/jaison").exists());
    assert_eq!(
        dep_support::git(&project.dir, &["status", "--porcelain"]),
        ""
    );
}

#[test]
fn a_repository_git_cannot_read_is_not_blamed_on_a_missing_init() {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");

    std::fs::remove_dir_all(project.dir.join(".git")).unwrap();
    std::fs::write(project.dir.join(".git"), "garbage\n").unwrap();
    let run = project.jacket(&["dep", "sync"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err
            .starts_with("error: git cannot use the repository at "),
        "{}",
        run.err
    );
    assert!(!run.err.contains("git init"), "{}", run.err);
}

#[test]
fn a_path_outside_the_project_is_refused_before_anything_runs() {
    let project = Project::waived(
        "[project]\nentry = [\"main.jai\"]\n\n[dependencies]\nlib = { git = \"a/b\", tag = \"v1\", path = \"../outside\" }\n",
    );
    let run = project.jacket(&["dep", "sync"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.contains("is not a folder inside the project"),
        "{}",
        run.err
    );
}

#[test]
fn an_entry_with_two_choices_is_refused() {
    let project = Project::waived(
        "[project]\nentry = [\"main.jai\"]\n\n[dependencies]\nlib = { git = \"a/b\", tag = \"v1\", rev = \"3f9c2a1\" }\n",
    );
    let run = project.jacket(&["dep", "list", "--offline"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains("more than one"), "{}", run.err);
}

#[test]
fn a_hook_s_repository_variables_do_not_redirect_git() {
    let (project, _) = added();
    let elsewhere = project.root.join("elsewhere");

    std::fs::create_dir_all(&elsewhere).unwrap();
    let run = project.jacket_env(
        &["dep", "list", "--offline"],
        &[
            ("GIT_DIR", elsewhere.to_str().unwrap()),
            ("GIT_WORK_TREE", elsewhere.to_str().unwrap()),
            ("GIT_INDEX_FILE", elsewhere.join("index").to_str().unwrap()),
        ],
    );

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("jaison"), "{}", run.out);
}

#[test]
fn a_relative_local_path_names_one_repository_for_every_command() {
    let (project, origin) = released();
    let name = origin
        .bare
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let run = project.jacket(&["dep", "add", &format!("../origins/{name}@v1.0.0")]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(project.dir.join("modules/jaison/module.jai").is_file());
    let toml = project.toml();

    // The manifest holds the path as the host spells it, escaped for TOML.
    assert!(toml.replace("\\\\", "/").contains(&origin.url()), "{toml}");
    let run = project.jacket(&["dep", "check"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[test]
fn non_ascii_names_keep_their_url_and_check_clean() {
    let (project, origin) = released();
    let run = project.jacket(&[
        "dep",
        "add",
        &format!("{}@v1.0.0", origin.url()),
        "--name",
        "caf\u{e9}",
    ]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    let run = project.jacket(&["dep", "check", "--offline"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(!run.err.contains("not a submodule"), "{}", run.err);
}

#[test]
fn a_removed_remote_is_reported_with_its_address_by_update_list_check_and_sync() {
    let (project, origin) = added();
    let url = origin.url();

    std::fs::remove_dir_all(&origin.bare).unwrap();
    let run = project.jacket(&["dep", "update"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains(&url), "{}", run.err);
    assert!(run.err.contains("note: check the address"), "{}", run.err);
    let run = project.jacket(&["dep", "list"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.out.contains("unreachable"), "{}", run.out);
    let run = project.jacket(&["dep", "check"]);

    assert_eq!(run.code, 1, "{}{}", run.out, run.err);
    assert!(
        run.err.contains(&url) || run.out.contains(&url),
        "{}{}",
        run.out,
        run.err
    );
    // A fresh clone cannot fetch what is gone: the address in git's message is named.
    dep_support::git(&project.dir, &["add", "-A"]);
    dep_support::git(&project.dir, &["commit", "-q", "-m", "deps"]);
    let clone = project.root.join("clone");

    dep_support::git(
        &project.root,
        &[
            "clone",
            "-q",
            project.dir.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    let run = dep_support::run_in(&clone, project.root.path(), &["dep", "sync"], &[]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains(&url), "{}", run.err);
}

// Unix only: the stand-in `ssh` is a shell script.
#[cfg(unix)]
#[test]
fn a_refused_login_says_so_and_names_the_address() {
    let (project, _) = released();
    let ssh = project.root.join("fake-ssh");

    test_support::program::write(
        &ssh,
        "#!/bin/sh\necho 'git@example.invalid: Permission denied (publickey).' >&2\nexit 255\n",
    );
    let url = "git@example.invalid:someone/lib.git";
    let run = project.jacket_env(
        &["dep", "add", &format!("{url}@v1")],
        &[("GIT_SSH_COMMAND", ssh.to_str().unwrap())],
    );

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(
        run.err.starts_with("error: git was not allowed to read "),
        "{}",
        run.err
    );
    assert!(run.err.contains(url), "{}", run.err);
    assert!(run.err.contains("SSH key"), "{}", run.err);
}

#[test]
fn listing_with_no_ssh_setting_anywhere_finishes() {
    let (project, _) = added();
    let run = project.jacket(&["dep", "list", "--offline"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

// Unix only: the stand-in `ssh` is a shell script.
#[cfg(unix)]
#[test]
fn ssh_from_the_projects_git_config_runs_without_prompting() {
    let (project, _) = released();
    let log = project.root.join("ssh-args");
    let ssh = project.root.join("logging-ssh");

    test_support::program::write(
        &ssh,
        format!(
            "#!/bin/sh\necho \"$@\" > {}\necho 'denied: Permission denied (publickey).' >&2\nexit 255\n",
            log.display()
        ),
    );
    dep_support::git(
        &project.dir,
        &["config", "core.sshCommand", ssh.to_str().unwrap()],
    );
    let run = project.jacket(&["dep", "add", "git@example.invalid:a/b.git@v1"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    let args = std::fs::read_to_string(&log).unwrap();

    assert!(args.contains("BatchMode=yes"), "{args}");
}

#[test]
fn update_changes_nothing_when_a_later_dependency_cannot_be_reached() {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");
    let first = Origin::new(&project.root, "first", MODULE);

    first.release("v1.0.0", &[]);
    let second = Origin::new(&project.root, "second", MODULE);

    second.release("v1.0.0", &[]);

    for origin in [&first, &second] {
        let run = project.jacket(&["dep", "add", &format!("{}@v1.0.0", origin.url())]);

        assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    }

    first.release("v1.1.0", &[("module.jai", "answer :: 2;\n")]);
    std::fs::remove_dir_all(&second.bare).unwrap();
    let before = project.toml();
    let run = project.jacket(&["dep", "update"]);

    assert_ne!(run.code, 0, "{}{}", run.out, run.err);
    assert_eq!(project.toml(), before, "{}", run.err);
    assert!(!run.out.contains("updated"), "{}", run.out);
    let sub = project.dir.join("modules/first");

    assert_eq!(
        std::fs::read_to_string(sub.join("module.jai")).unwrap(),
        "answer :: 42;\n"
    );
}

#[cfg(unix)]
#[test]
fn a_failed_clone_is_reported_even_when_looking_at_what_it_left_fails_too() {
    let (project, origin) = released();
    let path = dep_support::git_shim(
        project.root.path(),
        "case \"$*\" in\n\
         *submodule*add*) touch \"$SHIM_DIR/flag\"; echo 'fatal: injected clone failure' >&2; exit 128;;\n\
         *ls-files*) if [ -f \"$SHIM_DIR/flag\" ]; then echo 'fatal: injected listing failure' >&2; exit 128; fi;;\n\
         esac",
    );
    let run = project.jacket_env(
        &["dep", "add", &format!("{}@v1.0.0", origin.url())],
        &[("PATH", &path)],
    );

    assert_ne!(run.code, 0, "{}{}", run.out, run.err);
    let (first, rest) = run.err.split_once('\n').unwrap_or((&run.err, ""));

    assert!(
        first.contains("injected clone failure") || rest.contains("injected clone failure"),
        "{}",
        run.err
    );
    assert!(!first.contains("listing"), "{}", run.err);
}

#[cfg(unix)]
#[test]
fn a_replaced_vendored_copy_is_named_when_the_add_fails() {
    let (project, origin) = released();

    std::fs::create_dir_all(project.dir.join("modules/jaison")).unwrap();
    std::fs::write(project.dir.join("modules/jaison/module.jai"), "old :: 1;\n").unwrap();
    dep_support::git(&project.dir, &["add", "-A"]);
    dep_support::git(&project.dir, &["commit", "-q", "-m", "vendored"]);
    let path = dep_support::git_shim(
        project.root.path(),
        "case \"$*\" in *submodule*add*) echo 'fatal: injected' >&2; exit 128;; esac",
    );
    let run = project.jacket_env(
        &[
            "dep",
            "add",
            &format!("{}@v1.0.0", origin.url()),
            "--name",
            "jaison",
        ],
        &[("PATH", &path)],
    );

    assert_ne!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.err.contains("injected"), "{}", run.err);
    assert!(run.err.contains("git checkout HEAD --"), "{}", run.err);
}

#[cfg(unix)]
#[test]
fn a_remove_that_fails_leaves_the_entry_and_the_submodule() {
    let (project, _) = added();
    let before = (
        project.toml(),
        dep_support::git(&project.dir, &["ls-files", "-s"]),
    );
    let path = dep_support::git_shim(
        project.root.path(),
        "case \"$*\" in *deinit*) echo 'fatal: injected' >&2; exit 128;; esac",
    );
    let run = project.jacket_env(&["dep", "remove", "jaison"], &[("PATH", &path)]);

    assert_ne!(run.code, 0, "{}{}", run.out, run.err);
    assert!(run.err.contains("injected"), "{}", run.err);
    assert!(!run.out.contains("removed"), "{}", run.out);
    assert_eq!(
        (
            project.toml(),
            dep_support::git(&project.dir, &["ls-files", "-s"])
        ),
        before
    );
}

#[test]
fn the_reason_a_repository_cannot_be_read_is_git_s_cause() {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");
    let missing = project
        .root
        .join("nothing.git")
        .to_string_lossy()
        .replace('\\', "/");
    let run = project.jacket(&["dep", "add", &format!("{missing}@v1")]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    let first = run.err.lines().next().unwrap();

    assert!(first.contains("fatal: "), "{}", run.err);
    assert!(first.contains("nothing.git"), "{}", run.err);
}

#[test]
fn a_local_repository_whose_path_holds_spaces_can_be_added() {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");
    let origin = Origin::new(
        &project.root.join("has spaces"),
        "jaison",
        &[("module.jai", "parse :: () {}\n")],
    );

    origin.tag("v1.0.0");
    let run = project.jacket(&["dep", "add", &format!("{}@v1.0.0", origin.url())]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
    assert!(project.dir.join("modules/jaison/module.jai").is_file());
    let run = project.jacket(&["dep", "check"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[test]
fn a_copy_with_work_of_your_own_is_not_removed() {
    let (project, _origin) = added();
    let copy = project.dir.join("modules/jaison");
    let edited = "answer :: 43;\n";

    std::fs::write(copy.join("module.jai"), edited).unwrap();

    let refused = |what: &str| {
        let run = project.jacket(&["dep", "remove", "jaison"]);

        assert_eq!(run.code, 2, "{what}: {}{}", run.out, run.err);
        assert!(run.err.contains("work of your own"), "{what}: {}", run.err);
        assert!(project.toml().contains("jaison"), "{what}");
        assert_eq!(
            std::fs::read_to_string(copy.join("module.jai")).unwrap(),
            edited
        );
    };

    refused("an edit");
    // A commit that no remote has is lost with the clone too.
    dep_support::git(&copy, &["commit", "-q", "-a", "-m", "mine"]);
    refused("a commit");
}

#[test]
fn a_recorded_pin_whose_branch_is_gone_can_still_be_removed() {
    let (project, _origin) = added();
    let copy = project.dir.join("modules/jaison");

    // The pinned commit, on no branch or tag of the clone.
    for args in [
        &["tag", "-d", "v1.0.0"][..],
        &["remote", "remove", "origin"][..],
    ] {
        dep_support::git(&copy, args);
    }

    dep_support::git(&project.dir, &["add", "-A"]);
    dep_support::git(&project.dir, &["commit", "-q", "-m", "pin"]);
    let run = project.jacket(&["dep", "remove", "jaison"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[test]
fn commands_run_at_once_keep_each_other_s_changes() {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");
    let names = ["one", "two", "three", "four"];
    let origins: Vec<Origin> = names
        .iter()
        .map(|name| {
            let origin = Origin::new(&project.root, name, MODULE);

            origin.tag("v1.0.0");
            origin
        })
        .collect();

    let running: Vec<_> = origins
        .iter()
        .map(|origin| {
            std::process::Command::new(env!("CARGO_BIN_EXE_jacket"))
                .current_dir(&project.dir)
                .args(["dep", "add", &format!("{}@v1.0.0", origin.url())])
                .env("JACKET_NO_UPDATE_CHECK", "1")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let finished: Vec<_> = running
        .into_iter()
        .map(|add| add.wait_with_output().unwrap())
        .collect();

    for add in &finished {
        assert!(add.status.success(), "{add:?}");
    }

    for name in names {
        assert!(project.toml().contains(name), "{name}: {}", project.toml());
        assert!(
            project
                .dir
                .join("modules")
                .join(name)
                .join("module.jai")
                .is_file()
        );
    }

    let run = project.jacket(&["dep", "check"]);

    assert_eq!(run.code, 0, "{}{}", run.out, run.err);
}

#[cfg(unix)]
#[test]
fn an_interrupted_add_is_undone() {
    let project = Project::waived("[project]\nentry = [\"main.jai\"]\n");
    let origin = Origin::new(&project.root, "lib", MODULE);
    let before = project.toml();
    // Ctrl-C reaches jacket and git together, just after git added the submodule.
    let path = dep_support::git_shim(
        &project.root,
        "case \"$*\" in *\"submodule add\"*) \"$REAL\" \"$@\"; kill -INT -$PPID; sleep 5 ;; esac",
    );
    let run = project.jacket_env(&["dep", "add", &origin.url()], &[("PATH", &path)]);

    // Ended by the interrupt: 128 + SIGINT.
    assert_eq!(run.code, 130, "{}{}", run.out, run.err);
    assert_eq!(project.toml(), before);
    assert!(!project.dir.join("modules/lib").exists(), "{}", run.err);

    let again = project.jacket(&["dep", "add", &origin.url()]);

    assert_eq!(again.code, 0, "{}{}", again.out, again.err);
}

#[test]
fn an_entry_written_as_a_table_is_not_reported_removed() {
    let (project, _origin) = added();
    let toml = project.toml();
    let entry = toml.lines().find(|l| l.starts_with("jaison = ")).unwrap();
    let fields = entry
        .trim_start_matches("jaison = {")
        .trim_end_matches('}')
        .split(", ")
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n");
    let table = format!(
        "{}\n[dependencies.jaison]\n{fields}\n",
        toml.replace(&format!("{entry}\n"), "")
    );

    std::fs::write(project.dir.join("jacket.toml"), &table).unwrap();
    let run = project.jacket(&["dep", "remove", "jaison"]);

    assert_eq!(run.code, 2, "{}{}", run.out, run.err);
    assert!(run.err.contains("write it as one"), "{}", run.err);
    assert_eq!(project.toml(), table);
    assert!(project.dir.join("modules/jaison/module.jai").is_file());
}
