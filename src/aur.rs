use super::*;
use serde::Deserialize;

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
pub struct Package {
    pub name: String,
    pub version: String,
    pub package_base: String,
    pub description: Option<String>,
    pub maintainer: Option<String>,
    pub num_votes: u64,
    pub out_of_date: Option<u64>,
    #[serde(default)]
    pub depends: Vec<String>,
    #[serde(default)]
    pub make_depends: Vec<String>,
    #[serde(default)]
    pub check_depends: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
}

#[derive(Deserialize)]
struct Reply {
    error: Option<String>,
    results: Option<Vec<Package>>,
}

pub fn valid(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(['-', '.'])
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"@._+-".contains(&c))
}
fn rpc(op: &str, key: &str, values: &[String]) -> Result<Vec<Package>> {
    let mut c = Command::new("curl");
    c.args([
        "-q",
        "-fsS",
        "--max-time",
        "30",
        "--retry",
        "1",
        "-G",
        &format!("https://aur.archlinux.org/rpc/v5/{op}"),
    ]);
    for v in values {
        c.args(["--data-urlencode", &format!("{key}={v}")]);
    }
    let r: Reply = serde_json::from_str(&read(&mut c)?).context("AUR geçerli JSON döndürmedi")?;
    if let Some(e) = r.error {
        bail!("AUR: {}", clean(&e))
    }
    let packages = r.results.context("AUR yanıtı eksik")?;
    for p in &packages {
        ensure!(
            valid(&p.name)
                && valid(&p.package_base)
                && !p.version.is_empty()
                && !p.version.contains(char::is_whitespace)
                && !p.version.contains(char::is_control),
            "Geçersiz AUR verisi"
        );
    }
    Ok(packages)
}
pub fn info(names: &[String]) -> Result<Vec<Package>> {
    let mut all = vec![];
    for chunk in names.chunks(100) {
        all.extend(
            rpc("info", "arg%5B%5D", chunk)?
                .into_iter()
                .filter(|p| chunk.contains(&p.name)),
        );
    }
    Ok(all)
}
pub fn get(name: &str) -> Result<Package> {
    ensure!(valid(name), "Geçersiz paket adı");
    info(&[name.into()])?
        .pop()
        .with_context(|| format!("AUR'da bulunamadı: {name}"))
}
pub fn search(words: &[String]) -> Result<Vec<Package>> {
    let longest = words
        .iter()
        .max_by_key(|w| w.len())
        .context("Arama sözcüğü gerekli")?;
    let mut hits = rpc("search", "arg", std::slice::from_ref(longest))?;
    hits.retain(|p| {
        let s = format!(
            "{} {}",
            p.name,
            p.description.as_deref().unwrap_or_default()
        )
        .to_lowercase();
        words.iter().all(|w| s.contains(&w.to_lowercase()))
    });
    hits.sort_by_key(|p| (p.name != words[0], std::cmp::Reverse(p.num_votes)));
    Ok(hits)
}
impl Package {
    pub fn summary(&self) -> String {
        let status = if self.out_of_date.is_some() {
            paint(WARN, " [eski]")
        } else {
            String::new()
        };
        format!(
            "{} {} {}{}\n    {}",
            color::package(&format!("aur/{}", self.name)),
            paint(GOOD, &self.version),
            paint(REPO, format!("(+{})", self.num_votes)),
            status,
            clean(self.description.as_deref().unwrap_or(""))
        )
    }
    pub fn details(&self) {
        println!("{}", self.summary());
        for (label, value) in [
            ("Paket tabanı:", self.package_base.clone()),
            (
                "Bakımcı:",
                clean(self.maintainer.as_deref().unwrap_or("yok")),
            ),
            ("Bağımlılıklar:", clean(&self.depends.join(" "))),
            ("Derleme:", clean(&self.make_depends.join(" "))),
            ("Test:", clean(&self.check_depends.join(" "))),
        ] {
            println!("{} {value}", paint(REPO, label))
        }
        println!("https://aur.archlinux.org/packages/{}\n", self.name);
    }
}
pub fn updates(quiet: bool) -> Result<Vec<String>> {
    let local = query_list("-Qm")?;
    let versions: std::collections::BTreeMap<_, _> =
        local.lines().filter_map(|l| l.split_once(' ')).collect();
    let ignore = patterns("IgnorePkg")?;
    let groups = patterns("IgnoreGroup")?;
    let mut excluded = std::collections::HashSet::new();
    if !groups.is_empty() {
        for row in query_list("-Qg")?.lines() {
            if let Some((group, pkg)) = row.split_once(' ')
                && groups.iter().any(|g| g.matches(group))
            {
                excluded.insert(pkg.trim().to_owned());
            }
        }
    }
    let names = versions
        .keys()
        .filter(|n| !excluded.contains(**n) && !ignore.iter().any(|g| g.matches(n)))
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    let mut out = vec![];
    for p in info(&names)? {
        let old = versions[p.name.as_str()];
        if compare(&p.version, old)? > 0 {
            if quiet {
                println!("{}", p.name)
            } else {
                println!(
                    "{}",
                    color::entry(&format!("aur/{} {} -> {}", p.name, old, p.version))
                )
            }
            out.push(format!("aur/{}", p.name));
        }
    }
    Ok(out)
}
pub fn clone_base(base: &str, dir: &std::path::Path) -> Result<()> {
    ensure!(valid(base), "Geçersiz paket tabanı");
    ensure!(!dir.exists(), "Hedef zaten var: {}", dir.display());
    run(Command::new("git")
        .args([
            "clone",
            "--depth=1",
            "--",
            &format!("https://aur.archlinux.org/{base}.git"),
        ])
        .arg(dir))
}

fn patterns(key: &str) -> Result<Vec<glob::Pattern>> {
    read(Command::new("pacman-conf").arg(key))?
        .split_whitespace()
        .map(|s| Ok(glob::Pattern::new(s)?))
        .collect()
}
