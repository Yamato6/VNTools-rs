//! The program as `vntools`, which is how it runs its tasks.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn run(args: &[&str], folder: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vntools-gui"));
    let command = command.arg("--as-vntools").args(args).current_dir(folder);
    command.output().unwrap()
}

#[test]
fn tasks_run_and_tell_their_progress() {
    let root = std::env::temp_dir().join(format!("vntools-gui-command-{}", std::process::id()));
    fs::create_dir_all(root.join("files")).unwrap();
    for name in ["a.txt", "b.txt", "é.txt"] {
        fs::write(root.join("files").join(name), name).unwrap();
    }
    fs::write(root.join("names.txt"), "a.txt\né.txt\n").unwrap();
    let packed = run(&["fs", "pack", "files", "-o", "all.pd"], &root);
    let args = [
        "fs",
        "extract",
        "all.pd",
        "-o",
        "out",
        "--members",
        "names.txt",
    ];
    let extracted = run(&args, &root);
    let files = ["a.txt", "b.txt", "é.txt"].map(|name| fs::read(root.join("out").join(name)).ok());
    let failed = run(&["fs", "extract", "none.pd", "-o", "out"], &root);
    fs::remove_dir_all(&root).unwrap();

    assert!(packed.status.success(), "{packed:?}");
    assert!(extracted.status.success(), "{extracted:?}");
    let text = String::from_utf8(extracted.stdout).unwrap();
    assert!(
        text.lines().any(|line| line == "\u{1}progress 0 2"),
        "{text}"
    );
    assert_eq!(files, [Some(b"a.txt".to_vec()), None, Some("é.txt".into())]);
    assert!(!failed.status.success());
    assert!(
        String::from_utf8(failed.stderr)
            .unwrap()
            .starts_with("error: ")
    );
}
