use super::*;
use aur::Package;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Default)]
pub struct Plan {
    pub repo: BTreeSet<String>,
    deps: BTreeSet<String>,
    packages: BTreeMap<String, Package>,
    roots: BTreeSet<String>,
    order: Vec<String>,
}
fn split(spec: &str) -> (&str, &str) {
    spec.split_at(spec.find(['<', '>', '=']).unwrap_or(spec.len()))
}
fn satisfies(v: &str, req: &str) -> Result<bool> {
    if req.is_empty() {
        return Ok(true);
    }
    let version = req.trim_start_matches(['<', '>', '=']);
    ensure!(!version.is_empty(), "Eksik sürüm");
    let cmp = compare(v, version)?;
    Ok(match &req[..req.len() - version.len()] {
        "=" => cmp == 0,
        ">" => cmp > 0,
        "<" => cmp < 0,
        ">=" => cmp >= 0,
        "<=" => cmp <= 0,
        _ => bail!("Geçersiz sürüm koşulu"),
    })
}
fn installed(spec: &str) -> Result<bool> {
    let o = Command::new("pacman").args(["-T", "--", spec]).output()?;
    ensure!(
        o.status.success() || o.status.code() == Some(127),
        "pacman -T başarısız"
    );
    Ok(o.status.success())
}
fn repo_has(spec: &str) -> Result<bool> {
    let o = Command::new("pacman")
        .env("LC_ALL", "C")
        .args(["-Sp", "--print-format", "%n", "--noconfirm", "--", spec])
        .output()?;
    if !o.status.success() && !String::from_utf8_lossy(&o.stderr).contains("target not found:") {
        bail!("pacman: {}", String::from_utf8_lossy(&o.stderr))
    }
    Ok(o.status.success())
}
impl Plan {
    pub fn resolve(targets: &[String], needed: bool) -> Result<Self> {
        let mut plan = Self::default();
        for target in targets {
            let (prefix, name) = target.split_once('/').unwrap_or(("", target));
            ensure!(
                aur::valid(name) && (prefix.is_empty() || aur::valid(prefix)),
                "Geçersiz hedef: {target}"
            );
            if prefix != "aur" && repo_has(target)? {
                plan.repo.insert(target.clone());
                continue;
            }
            ensure!(
                prefix.is_empty() || prefix == "aur",
                "Depoda bulunamadı: {target}"
            );
            let p = aur::get(name)?;
            if needed && installed(&format!("{name}={}", p.version))? {
                continue;
            }
            plan.roots.insert(name.into());
            plan.packages.insert(name.into(), p);
        }
        // Discover dependencies first, then order package bases (including split packages).
        let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut pending: Vec<_> = plan.roots.iter().cloned().collect();
        let mut seen = BTreeSet::new();
        while let Some(name) = pending.pop() {
            if !seen.insert(name.clone()) {
                continue;
            }
            let p = plan.packages[&name].clone();
            let needs = edges.entry(p.package_base.clone()).or_default();
            for spec in p
                .depends
                .iter()
                .chain(&p.make_depends)
                .chain(&p.check_depends)
            {
                let (dep, req) = split(spec);
                ensure!(
                    aur::valid(dep) && !spec.contains(char::is_whitespace),
                    "Geçersiz bağımlılık"
                );
                if installed(spec)? {
                    continue;
                }
                if !plan.packages.contains_key(dep) {
                    if repo_has(spec)? {
                        plan.deps.insert(spec.clone());
                        continue;
                    }
                    if plan
                        .packages
                        .values()
                        .any(|q| q.package_base == p.package_base && q.provides.contains(spec))
                    {
                        continue;
                    }
                    plan.packages.insert(
                        dep.into(),
                        aur::get(dep).with_context(|| format!("{} için {spec} gerekli", p.name))?,
                    );
                }
                let child = &plan.packages[dep];
                ensure!(
                    satisfies(&child.version, req)?,
                    "{} için {spec} gerekli, AUR sürümü {}",
                    p.name,
                    child.version
                );
                if child.package_base != p.package_base {
                    needs.insert(child.package_base.clone());
                }
                pending.push(dep.to_owned());
            }
        }
        plan.order = order(edges)?;
        Ok(plan)
    }
    pub fn execute(&self, opts: &Opts) -> Result<()> {
        for r in &self.repo {
            println!("{} {r}", paint(REPO, "Depo:"))
        }
        for d in &self.deps {
            println!("{} {d}", paint(WARN, "Bağımlılık:"))
        }
        for b in &self.order {
            println!("{} {b}", paint(AUR, "AUR:"))
        }
        if opts.dry {
            return Ok(());
        }
        let tmp = tempfile::Builder::new().prefix("yayrs-").tempdir()?;
        if !self.order.is_empty() {
            ensure!(
                read(Command::new("id").arg("-u"))?.trim() != "0",
                "AUR derlemesini normal kullanıcıyla çalıştır"
            );
            for b in &self.order {
                let dir = tmp.path().join(b);
                aur::clone_base(b, &dir)?;
                review(&dir, opts)?;
            }
        }
        let mut flags = opts.flags();
        if opts.asdeps {
            flags.push("--asdeps")
        }
        if !self.repo.is_empty() {
            pacman(true, "-S", &flags, self.repo.iter())?
        }
        if !self.deps.is_empty() {
            let mut f = flags.clone();
            if !f.contains(&"--asdeps") {
                f.push("--asdeps")
            }
            if !f.contains(&"--needed") {
                f.push("--needed")
            }
            pacman(true, "-S", &f, self.deps.iter())?;
        }
        for b in &self.order {
            let dir = tmp.path().join(b);
            let wanted: BTreeSet<_> = self
                .packages
                .values()
                .filter(|p| &p.package_base == b)
                .map(|p| p.name.clone())
                .collect();
            run(Command::new("makepkg").current_dir(&dir).arg("--clean"))?;
            let list = read(
                Command::new("makepkg")
                    .current_dir(&dir)
                    .arg("--packagelist"),
            )?;
            let mut files = vec![];
            let mut found = BTreeSet::new();
            for path in list.lines() {
                let path = dir.join(path);
                ensure!(path.is_file(), "Paket çıktısı yok: {}", path.display());
                let name = read(Command::new("pacman").arg("-Qqp").arg("--").arg(&path))?;
                if wanted.contains(name.trim()) {
                    found.insert(name.trim().to_owned());
                    files.push(path);
                }
            }
            ensure!(found == wanted, "Beklenen paketler üretilemedi: {wanted:?}");
            let mut f = flags.clone();
            let indirect: Vec<_> = found.difference(&self.roots).collect();
            if indirect.len() == found.len() && !opts.asdeps {
                f.push("--asdeps")
            }
            pacman(true, "-U", &f, &files)?;
            if !opts.asdeps && !indirect.is_empty() && indirect.len() != found.len() {
                pacman(true, "-D", &["--asdeps"], indirect)?
            }
        }
        Ok(())
    }
}
fn order(mut edges: BTreeMap<String, BTreeSet<String>>) -> Result<Vec<String>> {
    let mut sorted = vec![];
    while !edges.is_empty() {
        let Some(next) = edges
            .iter()
            .find(|(_, v)| v.is_empty())
            .map(|(k, _)| k.clone())
        else {
            bail!("Döngüsel AUR bağımlılığı: {:?}", edges.keys())
        };
        edges.remove(&next);
        for v in edges.values_mut() {
            v.remove(&next);
        }
        sorted.push(next)
    }
    Ok(sorted)
}
pub fn review(dir: &Path, opts: &Opts) -> Result<()> {
    let path = dir.join("PKGBUILD");
    ensure!(
        path.symlink_metadata()?.is_file(),
        "PKGBUILD normal dosya olmalı"
    );
    println!(
        "{}\n{}",
        paint(BOLD, dir.display()),
        clean(&std::fs::read_to_string(path)?)
    );
    if !opts.yes {
        ensure!(matches!(ask("PKGBUILD ve ek dosyalar kullanıcı yetkilerinle çalışacak. Onaylıyor musun? [e/H] ")?.as_str(),"e"|"E"|"y"|"Y"),"İptal edildi")
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cycle() {
        assert!(
            order(BTreeMap::from([
                ("a".into(), BTreeSet::from(["b".into()])),
                ("b".into(), BTreeSet::from(["a".into()]))
            ]))
            .is_err()
        )
    }
    #[test]
    fn dependency_first() {
        assert_eq!(
            order(BTreeMap::from([
                ("a".into(), BTreeSet::from(["b".into()])),
                ("b".into(), BTreeSet::new())
            ]))
            .unwrap(),
            ["b", "a"]
        )
    }
    #[test]
    fn versions() {
        assert!(satisfies("1:1.0-2", ">=9").unwrap());
        assert!(!satisfies("1.0-1", ">1.0-2").unwrap());
    }
}
