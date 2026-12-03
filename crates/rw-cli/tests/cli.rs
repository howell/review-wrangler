//! End-to-end tests that run the built `rw` binary.

use std::process::Command;

fn rw() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rw"))
}

#[test]
fn prints_its_version() {
    let output = rw().arg("--version").output().expect("rw runs");
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("version is UTF-8");
    assert_eq!(stdout.trim(), format!("rw {}", env!("CARGO_PKG_VERSION")));
}
