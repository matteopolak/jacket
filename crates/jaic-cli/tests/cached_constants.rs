//! A library constant computed at compile time has the value a build with no cache gives it, in
//! whatever order programs share the cache.
use std::path::Path;
use std::process::Command;

/// The program prints a constant computed from `level`, which the second one changes first.
const PROGRAMS: [(&str, &str, &str); 2] = [
    (
        "one",
        "#import \"Basic\"; #import \"Mini\";\nmain :: () { a := LEVEL; print(\"%\\n\", a); }\n",
        "1\n",
    ),
    (
        "two",
        "#import \"Basic\"; #import \"Mini\";\n\
         main :: () { a := #run raise(); b := LEVEL; print(\"% %\\n\", a, b); }\n",
        "2 2\n",
    ),
];

fn library(root: &Path) {
    let stdlib = test_support::repo::root().join("stdlib");

    std::fs::create_dir_all(root.join("prelude")).unwrap();
    std::fs::create_dir_all(root.join("Mini")).unwrap();

    for file in std::fs::read_dir(stdlib.join("prelude")).unwrap() {
        let path = file.unwrap().path();

        if path.is_file() {
            std::fs::copy(&path, root.join("prelude").join(path.file_name().unwrap())).unwrap();
        }
    }

    std::fs::write(
        root.join("Mini/module.jai"),
        "level := 1;\n\
         raise :: () -> int { level += 1; return level; }\n\
         read_level :: () -> int { return level; }\n\
         LEVEL :: #run read_level();\n",
    )
    .unwrap();
}

/// Runs the programs numbered `order` one after the other with one cache.
fn same_in_order(order: &[usize], interpreted: bool) {
    let dir = test_support::TempDir::new("cached-constants");

    library(&dir.join("stdlib"));

    for &at in order {
        let (name, source, expected) = PROGRAMS[at];
        let entry = dir.join(format!("{name}.jai"));

        std::fs::write(&entry, source).unwrap();

        let mut jaic = test_support::jaic!();

        jaic.env("JAIC_STDLIB", dir.join("stdlib"))
            .arg(&entry)
            .arg("-import_dir")
            .arg(test_support::repo::root().join("stdlib"))
            .arg("-cache")
            .arg(dir.join("cache"));

        let output = if interpreted {
            jaic.arg("-interp").output().unwrap()
        } else {
            let program = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            let built = jaic.arg("-exe").arg(&program).output().unwrap();

            assert!(built.status.success(), "{built:?}");
            Command::new(program).output().unwrap()
        };

        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{name} in {order:?}"
        );
    }
}

#[test]
fn a_computed_constant_is_right_when_interpreted_with_a_cache() {
    for order in [[0, 1, 0, 1], [1, 0, 1, 0], [0, 0, 1, 1], [1, 1, 0, 0]] {
        same_in_order(&order, true);
    }
}

#[test]
fn a_computed_constant_is_right_in_a_debug_build_with_a_cache() {
    for order in [[0, 1, 0, 1], [1, 0, 1, 0], [0, 0, 1, 1], [1, 1, 0, 0]] {
        same_in_order(&order, false);
    }
}
