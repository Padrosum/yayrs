use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::{Command, Output},
};
fn fixture(args: &[&str]) -> (Output, String) {
    let dir = tempfile::tempdir().unwrap();
    let script = |name: &str, body: &str| {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    };
    script(
        "curl",
        r#"
 case "$*" in
 *'=demo') echo '{"results":[{"Name":"demo","PackageBase":"demo","Version":"2","NumVotes":0,"Depends":["helper>=1"]}]}' ;;
 *'=helper') echo '{"results":[{"Name":"helper","PackageBase":"helper","Version":"1","NumVotes":0}]}' ;;
 *) exit 1;; esac"#,
    );
    script(
        "pacman",
        r#"
 case "$1" in
 -Sp) echo "error: target not found: helper" >&2; exit 1;;
 -T) exit 127;;
 -Qqp) basename "$3" .pkg.tar.zst;;
 *) exit 2;; esac"#,
    );
    script(
        "git",
        r#"
 for dest do :; done
 echo git >> "$LOG"
 mkdir "$dest"
 echo 'pkgver=1' > "$dest/PKGBUILD"
 "#,
    );
    script(
        "makepkg",
        r#"
 file="$PWD/${PWD##*/}.pkg.tar.zst"
 case "$1" in
 --clean) echo "build ${PWD##*/}" >> "$LOG"; touch "$file";;
 --packagelist) echo "$file";;
 *) exit 2;; esac"#,
    );
    script("sudo", r#"echo "$*" >> "$LOG""#);
    let log = dir.path().join("trace");
    let result = Command::new(env!("CARGO_BIN_EXE_yayrs"))
        .env("PATH", format!("{}:/usr/bin", dir.path().display()))
        .env("LOG", &log)
        .args(args)
        .output()
        .unwrap();
    (result, fs::read_to_string(log).unwrap_or_default())
}
#[test]
fn dry_run_has_no_writes() {
    let (out, log) = fixture(&["-S", "--dry-run", "aur/demo"]);
    assert!(out.status.success(), "{out:?}");
    assert!(log.is_empty());
    assert_eq!(out.stdout, b"AUR: helper\nAUR: demo\n");
}
#[test]
fn closed_input_cancels_before_build() {
    let (out, log) = fixture(&["-S", "aur/demo"]);
    assert!(!out.status.success());
    assert_eq!(log, "git\n");
}
#[test]
fn installs_dependency_before_target() {
    let (out, log) = fixture(&["-S", "--noconfirm", "aur/demo"]);
    assert!(out.status.success(), "{out:?}");
    let steps: Vec<_> = log.lines().collect();
    assert_eq!(steps.len(), 6);
    assert_eq!(steps[2], "build helper");
    assert!(
        steps[3].starts_with("pacman -U")
            && steps[3].contains("--asdeps")
            && steps[3].ends_with("helper.pkg.tar.zst")
    );
    assert_eq!(steps[4], "build demo");
    assert!(!steps[5].contains("--asdeps") && steps[5].ends_with("demo.pkg.tar.zst"));
}

#[test]
fn updates_skip_ignored_packages_and_groups() {
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in [
        (
            "pacman-conf",
            "case $1 in IgnorePkg) echo 'skip-*';; IgnoreGroup) echo held;; esac",
        ),
        (
            "pacman",
            "case $1 in -Qm) printf 'skip-a 1\\nheld-b 1\\ndemo 1\\n';; -Qg) echo 'held held-b';; esac",
        ),
        (
            "curl",
            r#"case "$*" in *skip-a*|*held-b*) exit 2;; *demo*) echo '{"results":[{"Name":"demo","PackageBase":"demo","Version":"2","NumVotes":0}]}' ;; esac"#,
        ),
    ] {
        let p = dir.path().join(name);
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_yayrs"))
        .env("PATH", format!("{}:/usr/bin", dir.path().display()))
        .arg("-Quaq")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"demo\n");
}

#[test]
fn terminal_colors() {
    let version = |disable: bool| {
        let mut cmd = Command::new("script");
        cmd.args(["-qec", r#""$YAYRS" -V"#, "/dev/null"])
            .env("YAYRS", env!("CARGO_BIN_EXE_yayrs"))
            .env("TERM", "xterm-256color")
            .env_remove("NO_COLOR");
        if disable {
            cmd.env("NO_COLOR", "1");
        }
        let output = cmd.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        output.stdout
    };
    assert!(version(false).contains(&27));
    assert!(!version(true).contains(&27));
    let piped = Command::new(env!("CARGO_BIN_EXE_yayrs"))
        .arg("-V")
        .env_remove("NO_COLOR")
        .env("TERM", "xterm")
        .output()
        .unwrap();
    assert!(!piped.stdout.contains(&27));
}

#[test]
fn menu_numbers_from_bottom() {
    use std::{io::Write, process::Stdio};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pacman");
    fs::write(
        &path,
        r#"#!/bin/sh
case "$1" in
-Ss) printf 'core/top 1\nextra/middle 2\nextra/bottom 3\n';;
-S) echo "$*";;
*) exit 2;;
esac"#,
    )
    .unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    for (input, expected) in [
        ("1", "extra/bottom"),
        ("3 2", "core/top extra/middle"),
        ("0", ""),
        ("4", ""),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_yayrs"))
            .env("PATH", dir.path())
            .args(["--repo", "--dry-run", "test"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{input}").unwrap();
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(
            text.starts_with("  3 core/top 1\n  2 extra/middle 2\n  1 extra/bottom 3\n"),
            "{text}"
        );
        if expected.is_empty() {
            assert!(!out.status.success());
            assert!(!text.contains("--print"))
        } else {
            assert!(out.status.success());
            assert!(text.trim_end().ends_with(expected), "{text}")
        }
    }
}

#[test]
fn mixed_sources_keep_low_numbers_for_repos() {
    use std::{io::Write, process::Stdio};
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in [
        (
            "pacman",
            r#"case "$1" in -Ss) printf 'core/demo 1\nextra/demo-ui 2\n';; -Sp) exit 0;; *) exit 2;; esac"#,
        ),
        (
            "curl",
            r#"echo '{"results":[{"Name":"demo-git","PackageBase":"demo-git","Version":"3","NumVotes":1}]}'"#,
        ),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_yayrs"))
        .env("PATH", dir.path())
        .args(["--dry-run", "demo"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "1 3").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<_> = text.lines().filter(|s| !s.trim().is_empty()).collect();
    assert_eq!(
        lines,
        [
            "  3 aur/demo-git 3 (+1)",
            "  2 core/demo 1",
            "  1 extra/demo-ui 2",
            "Depo: extra/demo-ui",
            "AUR: demo-git"
        ]
    );
}
