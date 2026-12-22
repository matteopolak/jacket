//! A file the editor opened before it was saved keeps its identity when it is written.
#[cfg(unix)]
use std::sync::Arc;

#[cfg(unix)]
use super::*;

#[cfg(unix)]
#[test]
fn a_file_opened_before_it_exists_keeps_its_key_when_it_is_created() {
    let dir = std::env::temp_dir().join(format!("jailsp-identity-{}", std::process::id()));
    let real = dir.join("real");
    let link = dir.join("link");

    std::fs::create_dir_all(&real).unwrap();
    let _ = std::fs::remove_file(&link);

    std::os::unix::fs::symlink(&real, &link).unwrap();
    let environment = Environment {
        services: None,
        fs: Arc::new(jaic::filesystem::NativeFs),
        options: Arc::new(|_| jaic::sema::Options::host()),
    };
    let mut s = Session::new(Limits::default(), environment.clone());
    let path = link.join("new.jai");
    let uri = DocumentUri::parse(&format!("file://{}", path.display())).unwrap();

    s.open(uri, 1, "main :: () {}\n".into()).unwrap();
    let before = s.key(&environment, &path);

    std::fs::write(real.join("new.jai"), "main :: () {}\n").unwrap();
    s.file_changed(&path, true);
    let after = s.key(&environment, &path);

    assert_eq!(before, after);
    assert_eq!(after, s.key(&environment, &real.join("new.jai")));
    let _ = std::fs::remove_dir_all(&dir);
}
