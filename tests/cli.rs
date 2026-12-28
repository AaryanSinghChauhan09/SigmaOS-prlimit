// SPDX-License-Identifier: GPL-3.0-or-later
//! CLI integration tests for sigmaos-prlimit.

use std::process::Command;

fn prlimit(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sigmaos-prlimit"))
        .args(args)
        .output()
        .unwrap()
}

fn self_pid() -> String {
    std::process::id().to_string()
}

#[test]
fn version_string() {
    let o = prlimit(&["-V"]);
    assert!(o.status.success());
    assert_eq!(
        String::from_utf8_lossy(&o.stdout).trim(),
        "prlimit from util-linux 2.41.3"
    );
}

#[test]
fn full_table_self() {
    let pid = self_pid();
    let o = prlimit(&["-p", &pid]);
    assert!(o.status.success());
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("RESOURCE"));
    assert!(out.contains("DESCRIPTION"));
    assert!(out.contains("SOFT"));
    assert!(out.contains("HARD"));
    assert!(out.contains("UNITS"));
    assert!(out.contains("address space limit"));
    assert!(out.contains("core file size"));
}

#[test]
fn noheadings_raw() {
    let pid = self_pid();
    let o = prlimit(&["--raw", "--noheadings", "-p", &pid]);
    assert!(o.status.success());
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(!out.contains("RESOURCE"));
    assert!(out.contains("address\\x20space\\x20limit"));
}

#[test]
fn column_selection() {
    let pid = self_pid();
    let o = prlimit(&["-o", "RESOURCE,SOFT", "-p", &pid]);
    assert!(o.status.success());
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("RESOURCE"));
    assert!(out.contains("SOFT"));
    assert!(!out.contains("UNITS"));
}

#[test]
fn unknown_column_fails() {
    let o = prlimit(&["-o", "RES"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("unknown column: RES"));
}

#[test]
fn bad_pid() {
    let o = prlimit(&["-p", "notapid"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("invalid PID argument: 'notapid'"));
}

#[test]
fn pid_twice_rejected() {
    let pid = self_pid();
    let o = prlimit(&["-p", &pid, "-p", &pid]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("option --pid may be specified only once"));
}

#[test]
fn pid_and_command_mutually_exclusive() {
    let pid = self_pid();
    let o = prlimit(&["-p", &pid, "true"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr)
        .contains("options --pid and COMMAND are mutually exclusive"));
}

#[test]
fn bad_limit_parse() {
    let o = prlimit(&["--nofile=abc"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("failed to parse NOFILE limit"));
}

#[test]
fn soft_exceeds_hard() {
    let o = prlimit(&["--nofile=5:3"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr)
        .contains("the soft limit NOFILE cannot exceed the hard limit"));
}

#[test]
fn exec_command_success() {
    // exec mode prints nothing (buffered stdout lost on execvp).
    let o = prlimit(&["-n", "true"]);
    assert!(o.status.success());
    assert!(o.stdout.is_empty());
}

#[test]
fn exec_command_missing_rc127() {
    let o = prlimit(&["--nofile=1024:2048", "sigmaos-nonexistent-cmd-xyz"]);
    assert_eq!(o.status.code(), Some(127));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("failed to execute"), "got: {err}");
}

#[test]
fn exec_command_nonzero_propagates() {
    let o = prlimit(&["false"]);
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn dashdash_treated_as_command() {
    // `prlimit -- -p X` treats `-p` as the command name → exec fails.
    let o = prlimit(&["--", "-p", "1"]);
    assert_eq!(o.status.code(), Some(127));
}

#[test]
fn verbose_set_self() {
    // Set NOFILE to a safely-elevated hard range then restore.
    let o = prlimit(&["--verbose", "--nofile=65536:65536"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("NOFILE"), "got: {out}");
    let o2 = prlimit(&["--nofile=1024:4096"]);
    assert!(o2.status.success());
}

#[test]
fn try_help_only_for_getopt_errors() {
    let o = prlimit(&["--bogus"]);
    assert_eq!(o.status.code(), Some(1));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("unrecognized option '--bogus'"));
    assert!(err.contains("Try 'prlimit --help'"));
    let o2 = prlimit(&["-p", "abc"]);
    assert_eq!(o2.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&o2.stderr).contains("Try 'prlimit --help'"));
}
