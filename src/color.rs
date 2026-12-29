use std::{
    env,
    fmt::Display,
    io::{self, IsTerminal},
    sync::LazyLock,
};

pub const REPO: &str = "1;36";
pub const AUR: &str = "1;35";
pub const GOOD: &str = "1;32";
pub const WARN: &str = "1;33";
pub const ERROR: &str = "1;31";
pub const BOLD: &str = "1";

static ALLOWED: LazyLock<bool> = LazyLock::new(|| {
    env::var_os("NO_COLOR").is_none_or(|s| s.is_empty())
        && env::var_os("TERM").is_none_or(|s| s != "dumb")
});
static OUT: LazyLock<bool> = LazyLock::new(|| *ALLOWED && io::stdout().is_terminal());

fn style(enabled: bool, code: &str, s: impl Display) -> String {
    if enabled {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}
pub fn paint(code: &str, s: impl Display) -> String {
    style(*OUT, code, s)
}
pub fn err(code: &str, s: impl Display) -> String {
    style(*ALLOWED && io::stderr().is_terminal(), code, s)
}
pub fn pacman() -> &'static str {
    if *OUT { "always" } else { "never" }
}

pub fn package(target: &str) -> String {
    match target.split_once('/') {
        Some((repo, name)) => format!(
            "{}/{}",
            paint(if repo == "aur" { AUR } else { REPO }, repo),
            paint(BOLD, name)
        ),
        None => paint(BOLD, target),
    }
}
pub fn entry(line: &str) -> String {
    if !*OUT {
        return line.to_owned();
    }
    let Some((name, tail)) = line.split_once(' ') else {
        return package(line);
    };
    if let Some((old, new)) = tail.split_once(" -> ") {
        return format!(
            "{} {} -> {}",
            package(name),
            paint(WARN, old),
            paint(GOOD, new)
        );
    }
    let (version, rest) = tail.split_at(tail.find(' ').unwrap_or(tail.len()));
    format!("{} {}{rest}", package(name), paint(GOOD, version))
}
pub fn help() -> String {
    include_str!("help.txt")
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            let end = trimmed
                .find("  ")
                .or_else(|| trimmed.find(" — "))
                .unwrap_or(trimmed.len());
            let (left, right) = line.split_at(line.len() - trimmed.len() + end);
            let code = if left.contains("--noconfirm") {
                WARN
            } else if left.starts_with("  --") {
                AUR
            } else {
                REPO
            };
            format!("{}{right}", paint(code, left))
        })
        .collect::<Vec<_>>()
        .join("\n")
}
