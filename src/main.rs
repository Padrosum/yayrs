mod color;
use color::{AUR, BOLD, GOOD, REPO, WARN, paint};
mod aur;
mod plan;
use anyhow::{Context, Result, bail, ensure};
use std::{
    ffi::OsStr,
    io::{self, Write},
    path::Path,
    process::Command,
};

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}
fn ask(prompt: &str) -> Result<String> {
    eprint!("{}", color::err(WARN, prompt));
    io::stderr().flush()?;
    let mut s = String::new();
    io::stdin().read_line(&mut s)?;
    Ok(s.trim().into())
}
fn run(c: &mut Command) -> Result<()> {
    let status = c.status().with_context(|| format!("{c:?} başlatılamadı"))?;
    ensure!(status.success(), "{c:?}: {status}");
    Ok(())
}
fn read(c: &mut Command) -> Result<String> {
    let o = c.output().with_context(|| format!("{c:?} başlatılamadı"))?;
    ensure!(
        o.status.success(),
        "{c:?}: {}",
        clean(&String::from_utf8_lossy(&o.stderr))
    );
    Ok(String::from_utf8(o.stdout)?)
}
fn compare(a: &str, b: &str) -> Result<i32> {
    Ok(read(Command::new("vercmp").args([a, b]))?.trim().parse()?)
}
fn pacman(
    root: bool,
    op: &str,
    flags: &[&str],
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Result<()> {
    let mut c = if root {
        let mut cmd = Command::new("sudo");
        cmd.arg("pacman");
        cmd
    } else {
        Command::new("pacman")
    };
    run(c
        .arg(op)
        .args(["--color", color::pacman()])
        .args(flags)
        .arg("--")
        .args(args))
}
#[derive(Default)]
struct Opts {
    aur: bool,
    repo: bool,
    dry: bool,
    yes: bool,
    needed: bool,
    asdeps: bool,
    quiet: bool,
}
impl Opts {
    fn flags(&self) -> Vec<&'static str> {
        let mut f = vec![];
        if self.yes {
            f.push("--noconfirm")
        }
        if self.needed {
            f.push("--needed")
        }
        f
    }
}
fn search(words: &[String], o: &Opts, menu: bool) -> Result<Vec<String>> {
    ensure!(!words.is_empty(), "Arama sözcüğü gerekli");
    let mut items = vec![];
    if !o.repo {
        for p in aur::search(words)? {
            items.push((format!("aur/{}", p.name), p.summary()))
        }
    }
    if !o.aur {
        let res = Command::new("pacman")
            .args(["-Ss", "--color", "never", "--"])
            .args(words)
            .output()?;
        ensure!(
            res.status.success() || res.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&res.stderr)
        );
        let s = String::from_utf8(res.stdout)?;
        let mut lines = s.lines().peekable();
        while let Some(entry) = lines.next() {
            let mut desc = color::entry(entry);
            while lines
                .peek()
                .is_some_and(|s| s.starts_with(char::is_whitespace))
            {
                desc.push('\n');
                desc.push_str(lines.next().unwrap());
            }
            let target = entry.split_whitespace().next().unwrap_or("");
            if target.contains('/') {
                items.push((target.to_owned(), desc))
            }
        }
    }
    ensure!(!items.is_empty(), "Sonuç yok");
    // Keep selection order bottom-first while displaying the original search order.
    items.reverse();
    for (index, (target, desc)) in items.iter().enumerate().rev() {
        if menu {
            print!("{} ", paint(WARN, format!("{:>3}", index + 1)))
        }
        if o.quiet {
            println!("{}", target.split_once('/').unwrap().1)
        } else {
            println!("{desc}")
        }
    }
    if !menu {
        return Ok(vec![]);
    }
    let line = ask("Kurulacak numaralar (boşlukla ayır, Enter iptal): ")?;
    line.split_whitespace()
        .map(|s| {
            items
                .get(s.parse::<usize>()?.wrapping_sub(1))
                .map(|(target, _)| target.clone())
                .context("Geçersiz seçim")
        })
        .collect()
}
fn options(args: Vec<String>) -> Result<(String, Opts, Vec<String>)> {
    let mut op = String::new();
    let mut o = Opts::default();
    let mut names = vec![];
    let mut literal = false;
    for arg in args {
        if literal {
            names.push(arg);
            continue;
        }
        match arg.as_str() {
            "--" => literal = true,
            "--aur" | "-a" => o.aur = true,
            "--repo" | "-N" => o.repo = true,
            "--dry-run" => o.dry = true,
            "--needed" => o.needed = true,
            "--noconfirm" => o.yes = true,
            "--quiet" | "-q" => o.quiet = true,
            "--asdeps" => o.asdeps = true,
            "--sync" => op.push('S'),
            "--search" => op.push('s'),
            "--info" => op.push('i'),
            "--upgrades" | "--sysupgrade" => op.push('u'),
            "--refresh" => op.push('y'),
            "--help" => op.push('h'),
            "--version" => op.push('V'),
            "--getpkgbuild" => op.push('G'),
            "--query" => op.push('Q'),
            _ if arg.starts_with("--") => bail!("Desteklenmeyen seçenek: {arg}"),
            _ if arg.starts_with('-') => {
                for ch in arg[1..].chars() {
                    match ch {
                        'q' => o.quiet = true,
                        'a' => o.aur = true,
                        'N' => o.repo = true,
                        _ => op.push(ch),
                    }
                }
            }
            _ => names.push(arg),
        }
    }
    ensure!(!(o.aur && o.repo), "Tek kaynak seç");
    if op.is_empty() {
        op = if names.is_empty() { "Syu" } else { "Y" }.into()
    }
    Ok((op, o, names))
}
fn main() -> std::process::ExitCode {
    match execute() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{} {e:#}", color::err(color::ERROR, "yayrs:"));
            std::process::ExitCode::FAILURE
        }
    }
}
fn execute() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Native pacman operations retain their exact arguments and exit status.
    if let Some(first) = args.first() {
        let native = match first.as_str() {
            "--remove" | "--upgrade" | "--database" => Some(true),
            "--deptest" => Some(false),
            _ if first.starts_with("-R") || first.starts_with("-U") || first.starts_with("-D") => {
                Some(true)
            }
            _ if first.starts_with("-T") || first.starts_with("-F") => {
                Some(first.starts_with("-F") && first.contains('y'))
            }
            _ if (first.starts_with("-Q") || first == "--query")
                && (first == "--query" || !first.contains('u'))
                && !args.iter().any(|s| s == "-u" || s == "--upgrades") =>
            {
                Some(false)
            }
            _ => None,
        };
        if let Some(root) = native {
            ensure!(
                !args.iter().any(|s| s == "--dry-run"),
                "Bu işlem --dry-run desteklemiyor"
            );
            let mut c = Command::new(if root { "sudo" } else { "pacman" });
            if root {
                c.arg("pacman");
            }
            if !args
                .iter()
                .take_while(|a| a.as_str() != "--")
                .any(|a| a == "--color" || a.starts_with("--color="))
            {
                c.args(["--color", color::pacman()]);
            }
            std::process::exit(c.args(args).status()?.code().unwrap_or(1))
        }
    }
    let (op, o, mut names) = options(args)?;
    if o.repo && names.iter().any(|n| n.starts_with("aur/")) {
        bail!("Kaynak çelişkisi")
    }
    if matches!(op.as_str(), "G" | "Gp") && o.repo {
        bail!("Bu sürüm yalnız AUR kaynaklarını indirebilir")
    }
    match op.as_str() {
        "h" => println!("{}", color::help()),
        "V" => println!(
            "{} {}",
            paint(AUR, "yayrs"),
            paint(GOOD, env!("CARGO_PKG_VERSION"))
        ),
        "Ss" => {
            search(&names, &o, false)?;
        }
        "Si" => {
            ensure!(!names.is_empty(), "Paket adı gerekli");
            for n in names {
                if o.aur || n.starts_with("aur/") || (!o.repo && !repo_has_name(&n)?) {
                    aur::get(n.trim_start_matches("aur/"))?.details()
                } else {
                    pacman(false, "-Si", &[], [n])?
                }
            }
        }
        "G" | "Gp" => {
            ensure!(!names.is_empty(), "AUR paket adı gerekli");
            let tmp = tempfile::tempdir()?;
            let mut seen = std::collections::HashSet::new();
            for n in names {
                let base = aur::get(n.trim_start_matches("aur/"))?.package_base;
                if !seen.insert(base.clone()) {
                    continue;
                }
                let dir = if op == "G" {
                    Path::new(".").join(&base)
                } else {
                    tmp.path().join(&base)
                };
                if o.dry {
                    println!("{} {base}", paint(AUR, "AUR:"));
                    continue;
                }
                aur::clone_base(&base, &dir)?;
                if op == "Gp" {
                    print!("{}", std::fs::read_to_string(dir.join("PKGBUILD"))?)
                }
            }
        }
        "Yc" => {
            ensure!(names.is_empty(), "Yetim temizliği hedef almaz");
            let orphans = query_list("-Qdtq")?;
            if orphans.is_empty() {
                println!("Yetim paket yok");
                return Ok(());
            }
            println!("{orphans}");
            if !o.dry {
                pacman(true, "-Rns", &o.flags(), orphans.lines())?
            }
        }
        "Sl" | "Sg" | "Sgg" | "Sc" | "Scc" | "Sw" | "Sp" | "Sii" => {
            ensure!(
                !o.aur && !o.dry,
                "Yalnız pacman depoları için destekleniyor, --dry-run kullanılamaz"
            );
            let mut flags = o.flags();
            if o.quiet {
                flags.push("-q")
            }
            pacman(
                matches!(op.as_str(), "Sc" | "Scc" | "Sw"),
                &format!("-{op}"),
                &flags,
                names,
            )?;
        }
        "Ps" => {
            for (flag, label) in [
                ("-Qq", "Kurulu"),
                ("-Qeq", "Doğrudan"),
                ("-Qmq", "Yabancı"),
                ("-Qdtq", "Yetim"),
            ] {
                println!(
                    "{} {}",
                    paint(REPO, format!("{label}:")),
                    paint(GOOD, query_list(flag)?.lines().count())
                )
            }
        }
        "B" | "Bi" => {
            ensure!(names.len() <= 1, "Tek dizin gerekli");
            let dir = Path::new(names.first().map(String::as_str).unwrap_or("."));
            if o.dry {
                println!("makepkg: {}", dir.display());
                return Ok(());
            }
            plan::review(dir, &o)?;
            let mut c = Command::new("makepkg");
            c.current_dir(dir)
                .arg(if op == "Bi" { "-si" } else { "-s" });
            if o.yes {
                c.arg("--noconfirm");
            }
            run(&mut c)?;
        }
        "Qu" | "Pu" | "Su" | "Syu" | "Syyu" => {
            ensure!(names.is_empty(), "Hedefleri -S ile ayrı kur");
            let check = matches!(op.as_str(), "Qu" | "Pu") || o.dry;
            if !o.aur {
                if check {
                    for row in query_list(if o.quiet { "-Quq" } else { "-Qu" })?.lines() {
                        if o.quiet {
                            println!("{row}")
                        } else {
                            println!("{}", color::entry(row))
                        }
                    }
                } else {
                    pacman(true, &format!("-{op}"), &o.flags(), &names)?
                }
            }
            if !o.repo {
                let updates = aur::updates(o.quiet)?;
                if !check && !updates.is_empty() {
                    plan::Plan::resolve(&updates, true)?.execute(&o)?
                }
            }
        }
        "S" | "Y" => {
            if op == "Y" {
                names = search(&names, &o, true)?;
                if names.is_empty() {
                    return Ok(());
                }
            }
            ensure!(!names.is_empty(), "Paket adı gerekli");
            if o.repo {
                ensure!(
                    !names.iter().any(|n| n.starts_with("aur/")),
                    "Kaynak çelişkisi"
                );
                let mut flags = o.flags();
                if o.asdeps {
                    flags.push("--asdeps")
                }
                if o.dry {
                    flags.push("--print")
                }
                return pacman(!o.dry, "-S", &flags, names);
            }
            if o.aur {
                for n in &mut names {
                    if !n.starts_with("aur/") {
                        *n = format!("aur/{n}")
                    }
                }
            }
            plan::Plan::resolve(&names, o.needed)?.execute(&o)?
        }
        _ => bail!("Desteklenmeyen işlem: -{op}. yayrs --help"),
    }
    Ok(())
}
fn query_list(flag: &str) -> Result<String> {
    let out = Command::new("pacman").arg(flag).output()?;
    ensure!(
        out.status.success()
            || (out.status.code() == Some(1) && out.stdout.is_empty() && out.stderr.is_empty()),
        "pacman {flag}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8(out.stdout)?)
}
fn repo_has_name(name: &str) -> Result<bool> {
    Ok(Command::new("pacman")
        .args(["-Si", "--", name])
        .output()?
        .status
        .success())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults() {
        assert_eq!(options(vec![]).unwrap().0, "Syu");
        assert_eq!(options(vec!["foo".into()]).unwrap().0, "Y")
    }
    #[test]
    fn combined() {
        let (op, o, _) = options(vec!["-Sua".into(), "-q".into()]).unwrap();
        assert_eq!(op, "Su");
        assert!(o.aur && o.quiet)
    }
    #[test]
    fn invalid() {
        for s in [".", "..", "../x", "--config", "x\n", "a/b", ""] {
            assert!(!aur::valid(s))
        }
        assert!(aur::valid("libc++-git"))
    }
    #[test]
    fn conflict() {
        assert!(options(vec!["--repo".into(), "--aur".into()]).is_err())
    }
}
