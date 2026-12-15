//! Integration tests for sigmaos-pwd — spawn the real binary.

use std::process::Command;

fn pwd(args: &[&str], cwd: &std::path::Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_pwd"))
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

#[test]
fn prints_cwd() {
    let out = pwd(&[], std::path::Path::new("/tmp"));
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), "/tmp");
}

#[test]
fn logical_uses_pwd_env() {
    let out = Command::new(env!("CARGO_BIN_EXE_pwd"))
        .arg("-L")
        .current_dir("/tmp")
        .env("PWD", "/some/where/else")
        .output()
        .unwrap();
    // PWD names a different inode -> rejected -> physical /tmp
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), "/tmp");
}

#[test]
fn physical_avoids_symlinks() {
    let dir = std::env::temp_dir().join(format!("sigmapwd-{}", std::process::id()));
    let real = dir.join("real");
    let link = dir.join("link");
    std::fs::create_dir_all(&real).unwrap();
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&real, &link).unwrap();

    let out = pwd(&["-P"], &link);
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
    assert!(s.ends_with("real"), "expected physical path, got {s}");

    let out_l = pwd(&["-L"], &link);
    let sl = String::from_utf8_lossy(&out_l.stdout)
        .trim_end()
        .to_string();
    // -L may keep the symlinked PWD if the shell set it; either way it
    // must be an absolute path naming the same directory.
    assert!(sl.starts_with('/'));

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn extra_operands_warn_but_succeed() {
    let out = pwd(&["foo", "bar"], std::path::Path::new("/tmp"));
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("ignoring non-option arguments"));
}

#[test]
fn unknown_option_fails() {
    let out = pwd(&["--bogus"], std::path::Path::new("/tmp"));
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unrecognized option '--bogus'"));
}

#[test]
fn version_and_help() {
    let v = pwd(&["--version"], std::path::Path::new("/tmp"));
    assert!(v.status.success());
    assert!(String::from_utf8_lossy(&v.stdout).contains("(SigmaOS)"));
    let h = pwd(&["--help"], std::path::Path::new("/tmp"));
    assert!(h.status.success());
    assert!(String::from_utf8_lossy(&h.stdout).contains("--logical"));
}
