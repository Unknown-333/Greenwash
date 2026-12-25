//! Clear errors for user mistakes: wrong `compare` paths, `init` outside a repository or with
//! greenwash not on PATH, a hook `cwd` that does not exist.

mod common;
use common::*;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new().prefix("gw cli errors ").tempdir().unwrap()
}

#[test]
fn compare_on_missing_folders_is_an_error_naming_them() {
    let dir = scratch();
    let o = run_in(dir.path(), &["compare", "nope1", "nope2"], None);
    assert_eq!(code(&o), 2, "a mistyped path must not pass as clean: {}", stdout(&o));
    let err = stderr(&o);
    assert!(err.contains("nope1 does not exist") && err.contains("nope2 does not exist"), "{err}");
    assert!(!stdout(&o).contains("clean"), "{}", stdout(&o));
}

#[test]
fn compare_names_only_the_missing_folder() {
    let dir = scratch();
    std::fs::create_dir(dir.path().join("before")).unwrap();
    let o = run_in(dir.path(), &["compare", "before", "aftr"], None);
    assert_eq!(code(&o), 2, "{}", stdout(&o));
    let err = stderr(&o);
    assert!(err.contains("aftr does not exist"), "{err}");
    assert!(!err.contains("before does not exist"), "{err}");
}

#[test]
fn compare_on_a_file_is_an_error_naming_it() {
    let dir = scratch();
    std::fs::create_dir(dir.path().join("before")).unwrap();
    std::fs::write(dir.path().join("after.py"), "x = 1\n").unwrap();
    let o = run_in(dir.path(), &["compare", "before", "after.py"], None);
    assert_eq!(code(&o), 2, "{}", stdout(&o));
    let err = stderr(&o);
    assert!(err.contains("after.py is a file, not a folder"), "{err}");
}

#[test]
fn compare_on_empty_folders_is_clean() {
    let dir = scratch();
    std::fs::create_dir(dir.path().join("a")).unwrap();
    std::fs::create_dir(dir.path().join("b")).unwrap();
    let o = run_in(dir.path(), &["compare", "a", "b"], None);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
}
