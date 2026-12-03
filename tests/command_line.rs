//! The command line, tried on the built program. Nothing here opens a window or the scope.

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ownoscope")).args(args).output().unwrap()
}

#[test]
fn version() {
    for flag in ["--version", "-V"] {
        let out = run(&[flag]);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), format!("ownoscope {}", env!("CARGO_PKG_VERSION")));
    }
}

#[test]
fn unknown_arguments_are_refused() {
    for arg in ["--verison", "capture.csv"] {
        let out = run(&[arg]);
        assert_eq!(out.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&out.stderr).contains(arg));
    }
}

#[test]
fn a_reader_that_has_gone_is_no_fault() {
    for args in [["--help"], ["--version"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let status = Command::new(env!("CARGO_BIN_EXE_ownoscope")).args(args).stdout(writer).status().unwrap();
        assert!(status.success(), "{args:?}: {status}");
    }
}
