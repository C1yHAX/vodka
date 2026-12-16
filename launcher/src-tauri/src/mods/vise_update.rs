//! Windows VISE runner updates. Only replace files we can identify in the
//! previous official archive. Never run the bundled installer or enable a mod.
use super::{PROXY, check_dir, metadata, proxy, read_optional, safe_name, vise_config};
use crate::updater;
use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::NamedTempFile;

const REPO: &str = "letilav0/VISE";
const MANIFEST: &str = "vise-bundle.json";
const CORE: &str = "vise_core.dll";
const LUAU: &str = "plugins/vise-luau.asi";
const LIMIT: u64 = 64 * 1024 * 1024;
type Files = BTreeMap<String, Vec<u8>>;

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn version(s: &str) -> Result<&str> {
    ensure!(
        s.split('.').count() == 3
            && s.split('.')
                .all(|n| n.parse::<u32>().is_ok_and(|i| i.to_string() == n)),
        "Unsupported VISE version"
    );
    Ok(s)
}

fn manifest(bytes: &[u8]) -> Result<Value> {
    let v: Value = serde_json::from_slice(bytes)?;
    ensure!(
        v["schema"] == "vise.bundle_manifest.v1"
            && v["platform"] == "windows-x64"
            && v["entry_proxy"] == PROXY
            && v["core_library"] == CORE
            && v["target_build"] == "1.0.2.1"
            && v["abi"] == "1.1",
        "Incompatible VISE bundle"
    );
    version(v["version"].as_str().context("Missing VISE version")?)?;
    Ok(v)
}

fn required(path: &Path) -> Result<Vec<u8>> {
    read_optional(path, LIMIT)?.with_context(|| format!("Missing {}", path.display()))
}

pub(super) fn local(root: &Path) -> Result<(String, bool)> {
    let v = manifest(&required(&root.join(MANIFEST))?)?;
    let scripts = vise_config(root)?.scripts;
    let keys = v.get("cnf_keys").is_some()
        || [
            "leonida_rebalance.luau",
            "leonida_rebalance.luau.off",
            ".disabled/leonida_rebalance.luau",
            "lib/lr_estate.luau",
        ]
        .iter()
        .any(|name| scripts.join(name).exists());
    Ok((v["version"].as_str().unwrap().to_owned(), keys))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bundle {
    version: String,
    name: String,
    size: u64,
    sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    installed: String,
    latest: Bundle,
    baseline: Option<Bundle>,
    keys: bool,
    compatible: bool,
}

fn parse_release(data: &Value) -> Result<Bundle> {
    ensure!(
        data["draft"] == false && data["prerelease"] == false,
        "Expected a stable VISE release"
    );
    let tag = data["tag_name"]
        .as_str()
        .and_then(|tag| tag.strip_prefix('v'))
        .context("Missing VISE tag")?;
    let v = version(tag)?;
    let name = format!("VISE-Runner-Bundle-{v}-windows-x64.zip");
    let mut assets = data["assets"]
        .as_array()
        .context("Missing assets")?
        .iter()
        .filter(|a| a["name"] == name);
    let asset = assets.next().context("No Windows x64 VISE runner")?;
    ensure!(
        assets.next().is_none() && asset["state"] == "uploaded",
        "Ambiguous VISE archive"
    );
    let size = asset["size"]
        .as_u64()
        .context("Unknown VISE download size")?;
    let sha = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .context("Missing VISE SHA-256")?;
    ensure!(
        (1..=LIMIT).contains(&size)
            && sha.len() == 64
            && sha.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid VISE checksum or size"
    );
    Ok(Bundle {
        version: v.to_owned(),
        name,
        size,
        sha256: sha.to_ascii_lowercase(),
    })
}

fn release(client: &Client, route: &str) -> Result<Bundle> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/{route}");
    let mut body = Vec::new();
    client
        .get(url)
        .send()?
        .error_for_status()?
        .take(1024 * 1024)
        .read_to_end(&mut body)?;
    parse_release(&serde_json::from_slice(&body)?)
}

// A Keys build is a separately tested local companion, never a DLL chosen by
// remote release metadata. Require the exact installed pair and target ZIP.
fn companion(base: &Path, root: &Path, offer: &Offer) -> Result<Vec<u8>> {
    let dir = base.join("vise-updates").join(&offer.latest.version);
    ensure!(check_dir(&dir)?, "A matching Keys build is required");
    let meta: Value = serde_json::from_slice(&required(&dir.join("keys.json"))?)?;
    let core = required(&dir.join(CORE))?;
    let luau = installed_path(root, LUAU)?.context("Missing Keys Luau plug-in")?;
    ensure!(
        meta["schema"] == "cnf.vise.keys.v1"
            && meta["from"] == offer.installed
            && meta["to"] == offer.latest.version
            && meta["archive"] == offer.latest.sha256
            && meta["old_core"] == digest(&required(&root.join(CORE))?)
            && meta["old_luau"] == digest(&required(&luau)?)
            && meta["core"] == digest(&core)
            && core.starts_with(b"MZ"),
        "Keys build mismatch"
    );
    Ok(core)
}

pub fn check(base: &Path, root: &Path) -> Result<Offer> {
    let (installed, keys) = local(root)?;
    let client = updater::http_client(Duration::from_secs(18), updater::Source::Cnf)?;
    let latest = release(&client, "latest")?;
    let mut offer = Offer {
        installed,
        keys,
        latest,
        baseline: None,
        compatible: true,
    };
    if updater::is_newer(&offer.installed, &offer.latest.version) {
        offer.compatible = !keys || companion(base, root, &offer).is_ok();
        if offer.compatible {
            let previous = release(&client, &format!("tags/v{}", offer.installed))?;
            ensure!(
                previous.version == offer.installed,
                "VISE baseline mismatch"
            );
            offer.baseline = Some(previous);
        }
    }
    Ok(offer)
}

fn download(client: &Client, b: &Bundle) -> Result<Vec<u8>> {
    let url = format!(
        "https://github.com/{REPO}/releases/download/v{}/{}",
        b.version, b.name
    );
    let mut bytes = Vec::new();
    client
        .get(url)
        .send()?
        .error_for_status()?
        .take(b.size + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn managed(name: &str) -> bool {
    matches!(
        name,
        MANIFEST
            | CORE
            | PROXY
            | "ViceHook.dll"
            | LUAU
            | "plugins/vise-menu.asi"
            | "plugins/vise-mnk.asi"
            | "plugins/vise-vfs.asi"
            | "plugins/.disabled/vise-console.asi"
            | "profiles/1.0.2.1.json"
            | "profiles/natives.1.0.2.1.json"
    ) || name.strip_prefix("scripts/lib/").is_some_and(|s| {
        safe_name(s) && !s.contains(['/', '\\']) && (s.ends_with(".luau") || s.ends_with(".png"))
    })
}

fn unpack(b: &Bundle, bytes: Vec<u8>) -> Result<Files> {
    ensure!(
        bytes.len() as u64 == b.size && digest(&bytes) == b.sha256,
        "VISE SHA-256 mismatch"
    );
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    let prefix = format!(
        "{}/",
        b.name
            .strip_suffix(".zip")
            .context("Invalid VISE archive")?
    );
    ensure!(zip.len() <= 4096, "Too many VISE files");
    let mut files = Files::new();
    let mut seen = HashSet::new();
    let mut left = LIMIT * 2;
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        let name = f
            .name()
            .strip_prefix(&prefix)
            .context("Unexpected VISE archive root")?
            .to_owned();
        if f.is_dir() {
            continue;
        }
        ensure!(
            !f.is_symlink()
                && !name.contains(['\\', ':'])
                && name.split('/').all(|s| !matches!(s, "" | "." | ".."))
                && seen.insert(name.to_ascii_lowercase()),
            "Unsafe VISE archive entry"
        );
        if !managed(&name) {
            continue;
        }
        let size = f.size();
        ensure!(size <= left && size <= LIMIT, "Oversized VISE file");
        left -= size;
        let mut data = Vec::new();
        f.take(size + 1).read_to_end(&mut data)?;
        ensure!(data.len() as u64 == size && size > 0, "Invalid VISE entry");
        files.insert(name, data);
    }
    let m = manifest(files.get(MANIFEST).context("Missing VISE manifest")?)?;
    ensure!(
        m["version"] == b.version
            && [CORE, PROXY, LUAU]
                .iter()
                .all(|n| files.get(*n).is_some_and(|x| x.starts_with(b"MZ"))),
        "Invalid VISE runtime"
    );
    Ok(files)
}

fn installed_path(root: &Path, name: &str) -> Result<Option<PathBuf>> {
    if name == PROXY {
        return proxy(root).map(Some);
    }
    if name.starts_with("plugins/") {
        let file = name.rsplit('/').next().unwrap();
        let items = super::scan(&vise_config(root)?.plugins, Some("asi"))?;
        let mut matching = items
            .into_iter()
            .filter(|x| x.name.eq_ignore_ascii_case(file));
        let path = matching.next().map(|x| x.path);
        ensure!(matching.next().is_none(), "Multiple copies of {file}");
        return Ok(path);
    }
    let path = if let Some(lib) = name.strip_prefix("scripts/lib/") {
        vise_config(root)?.scripts.join("lib").join(lib)
    } else {
        root.join(name)
    };
    check_dir(path.parent().context("Missing parent")?)?;
    Ok(metadata(&path)?.map(|_| path))
}

struct Change {
    path: PathBuf,
    before: Vec<u8>,
    after: Vec<u8>,
}

fn plan(
    base: &Path,
    root: &Path,
    offer: &Offer,
    old: Files,
    mut new: Files,
) -> Result<Vec<Change>> {
    ensure!(
        check_dir(root)? && local(root)? == (offer.installed.clone(), offer.keys),
        "VISE installation changed"
    );
    for name in [".vise-stage-manifest.json", ".vise-manage-manifest.json"] {
        ensure!(
            metadata(&root.join(name))?.is_none(),
            "Managed VISE installation. Use its original manager."
        );
    }
    if offer.keys {
        new.insert(CORE.into(), companion(base, root, offer)?);
    }
    // Validate the replacement before changing even an unrelated file.
    // The official Windows proxy must still implement VISE bootstrap.
    ensure!(super::is_vise_proxy(&new[PROXY]), "Unexpected VISE proxy");
    let mut changes = Vec::new();
    let mut total = 0;
    for (name, original) in old {
        if name == MANIFEST {
            continue;
        }
        let Some(path) = installed_path(root, &name)? else {
            ensure!(
                name != CORE && (!offer.keys || name != LUAU),
                "Missing required VISE file"
            );
            continue;
        };
        let before = required(&path)?;
        if !(offer.keys && matches!(name.as_str(), CORE | LUAU)) {
            ensure!(
                before == original,
                "Modified file protected: {}",
                path.display()
            );
        }
        let after = new
            .remove(&name)
            .with_context(|| format!("The new VISE package no longer supplies {name}"))?;
        if before != after {
            total += before.len();
            ensure!(total <= 128 * 1024 * 1024, "Oversized installation");
            changes.push(Change {
                path,
                before,
                after,
            });
        }
    }
    // A reduced bundle must not claim optional plug-ins from the full archive.
    let path = root.join(MANIFEST);
    let before = required(&path)?;
    let mut m = manifest(&before)?;
    m["version"] = Value::String(offer.latest.version.clone());
    if offer.keys {
        m["cnf_keys"] = Value::Bool(true);
    }
    let after = serde_json::to_vec_pretty(&m)?;
    changes.push(Change {
        path,
        before,
        after,
    });
    Ok(changes)
}

fn replace(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().context("Missing VISE folder")?;
    ensure!(check_dir(parent)?, "Missing VISE folder");
    let mut staged = NamedTempFile::new_in(parent)?;
    staged.write_all(data)?;
    staged.as_file().sync_all()?;
    staged.persist(path)?;
    Ok(())
}

fn apply(
    root: &Path,
    from: &str,
    changes: &[Change],
    write: impl Fn(&Path, &[u8]) -> Result<()>,
) -> Result<PathBuf> {
    let backups = root.join("vise-backups");
    super::create_dir(&backups)?;
    let backup = tempfile::Builder::new()
        .prefix(&format!("v{from}-"))
        .tempdir_in(backups)?;
    for item in changes {
        let saved = backup.path().join(item.path.strip_prefix(root)?);
        fs::create_dir_all(saved.parent().unwrap())?;
        let mut file = fs::File::create_new(&saved)?;
        file.write_all(&item.before)?;
        file.sync_all()?;
        ensure!(
            required(&saved)? == item.before,
            "VISE backup verification failed"
        );
    }
    let backup = backup.keep();
    let mut written = 0;
    let result = (|| -> Result<()> {
        for item in changes {
            ensure!(
                check_dir(item.path.parent().unwrap())? && required(&item.path)? == item.before,
                "VISE changed during the update"
            );
            write(&item.path, &item.after)?;
            written += 1;
            ensure!(
                required(&item.path)? == item.after,
                "VISE write verification failed"
            );
        }
        Ok(())
    })();
    if let Err(e) = result {
        let mut failed = Vec::new();
        for item in changes[..written].iter().rev() {
            if replace(&item.path, &item.before).is_err()
                || required(&item.path).ok().as_ref() != Some(&item.before)
            {
                failed.push(item.path.display().to_string());
            }
        }
        ensure!(
            failed.is_empty(),
            "VISE rollback incomplete: {failed:?}. Backup: {}",
            backup.display()
        );
        return Err(e).context("VISE update cancelled. Previous files restored");
    }
    Ok(backup)
}

pub struct Prepared {
    offer: Offer,
    old: Files,
    new: Files,
}

pub fn prepare(base: &Path, root: &Path, expected: Offer) -> Result<Prepared> {
    let offer = check(base, root)?;
    ensure!(
        offer == expected && offer.compatible,
        "VISE release changed. Check again."
    );
    let previous = offer
        .baseline
        .as_ref()
        .context("No VISE update available")?;
    let client = updater::http_client(Duration::from_secs(120), updater::Source::Cnf)?;
    let old = unpack(previous, download(&client, previous)?)?;
    let new = unpack(&offer.latest, download(&client, &offer.latest)?)?;
    Ok(Prepared { offer, old, new })
}

pub fn install(base: &Path, root: &Path, prepared: Prepared) -> Result<PathBuf> {
    let Prepared { offer, old, new } = prepared;
    let _closing = updater::begin_file_transaction()?;
    let changes = plan(base, root, &offer, old, new)?;
    apply(root, &offer.installed, &changes, replace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;

    fn release_data() -> Value {
        json!({"tag_name":"v0.6.2","draft":false,"prerelease":false,
          "assets":[{"name":"VISE-Runner-Bundle-0.6.2-windows-x64.zip","digest":format!("sha256:{}","a".repeat(64)),"size":12345,"state":"uploaded"}]})
    }

    #[test]
    fn only_a_unique_stable_windows_runner_with_a_digest_is_accepted() {
        let v = release_data();
        assert_eq!(parse_release(&v).unwrap().version, "0.6.2");
        for (key, bad) in [
            ("tag_name", json!("v0.6.2-rc")),
            ("tag_name", json!("v../../x")),
            ("draft", json!(true)),
            ("prerelease", json!(true)),
        ] {
            let mut r = v.clone();
            r[key] = bad;
            assert!(parse_release(&r).is_err());
        }
        for (key, bad) in [
            ("name", json!("SDK.zip")),
            ("size", json!(LIMIT + 1)),
            ("digest", json!("")),
            ("state", json!("new")),
        ] {
            let mut r = v.clone();
            r["assets"][0][key] = bad;
            assert!(parse_release(&r).is_err());
        }
        let mut r = v.clone();
        r["assets"]
            .as_array_mut()
            .unwrap()
            .push(v["assets"][0].clone());
        assert!(parse_release(&r).is_err());
        let mut b = parse_release(&v).unwrap();
        b.size = 4;
        assert!(
            unpack(&b, vec![0; 4])
                .unwrap_err()
                .to_string()
                .contains("SHA-256")
        );
        assert!(!managed("scripts/lib/../x.luau"));
        assert!(!managed("scripts/leonida_rebalance.luau"));
        assert!(!managed("vodka.exe"));
        assert!(!managed("vise.ini"));
    }

    #[test]
    fn write_failure_restores_every_file_and_late_edits_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let changes: Vec<_> = ["a", "b", "c"]
            .into_iter()
            .map(|n| {
                let path = root.join(n);
                fs::write(&path, n).unwrap();
                Change {
                    path,
                    before: n.as_bytes().to_vec(),
                    after: vec![0],
                }
            })
            .collect();
        let n = Cell::new(0);
        let err = apply(root, "0.6.0", &changes, |path, data| {
            n.set(n.get() + 1);
            ensure!(n.get() != 3, "test failure");
            replace(path, data)
        })
        .unwrap_err();
        assert_eq!(n.get(), 3);
        assert!(err.to_string().contains("restored"));
        for c in &changes {
            assert_eq!(required(&c.path).unwrap(), c.before);
        }
        fs::write(root.join("b"), b"edited").unwrap();
        assert!(apply(root, "0.6.0", &changes, replace).is_err());
        assert_eq!(required(&root.join("a")).unwrap(), b"a");
        assert_eq!(required(&root.join("b")).unwrap(), b"edited");
    }

    #[test]
    fn an_unknown_keys_build_cannot_use_the_stock_core() {
        let base = tempfile::tempdir().unwrap();
        let offer = Offer {
            installed: "0.6.0".into(),
            latest: parse_release(&release_data()).unwrap(),
            keys: true,
            compatible: false,
            baseline: None,
        };
        assert!(companion(base.path(), base.path(), &offer).is_err());
    }

    #[test]
    #[ignore = "Two verified runner archives and an isolated Keys fixture"]
    fn check_vise_archives() {
        let fixture = PathBuf::from(std::env::var_os("VODKA_TEST_VISE_DIR").unwrap());
        let base = fixture.join("userdata");
        let load = |v: &str| {
            let value: Value =
                serde_json::from_slice(&required(&fixture.join(format!("{v}.json"))).unwrap())
                    .unwrap();
            let b = parse_release(&value).unwrap();
            let files = unpack(&b, required(&fixture.join(&b.name)).unwrap()).unwrap();
            (b, files)
        };
        let (previous, old) = load("0.6.0");
        let (latest, new) = load("0.6.2");
        let mut offer = Offer {
            installed: previous.version.clone(),
            latest,
            baseline: Some(previous),
            keys: false,
            compatible: true,
        };
        let tmp = tempfile::tempdir().unwrap();
        let stock = tmp.path();
        for (name, data) in &old {
            let path = stock.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
        fs::rename(stock.join(PROXY), stock.join(super::super::PROXY_OFF)).unwrap();
        let plugin = stock.join(LUAU);
        fs::write(&plugin, "manual edit").unwrap();
        assert!(
            plan(&base, stock, &offer, old.clone(), new.clone())
                .err()
                .unwrap()
                .to_string()
                .contains("Modified file")
        );
        fs::write(&plugin, &old[LUAU]).unwrap();
        let changes = plan(&base, stock, &offer, old.clone(), new.clone()).unwrap();
        apply(stock, &offer.installed, &changes, replace).unwrap();
        assert_eq!(local(stock).unwrap(), ("0.6.2".into(), false));
        assert_eq!(proxy(stock).unwrap(), stock.join(super::super::PROXY_OFF));
        assert_eq!(required(&stock.join(CORE)).unwrap(), new[CORE]);
        let keys_copy = tempfile::tempdir().unwrap();
        let root = keys_copy.path().to_owned();
        let source = fixture.join("installed");
        for name in [
            MANIFEST,
            CORE,
            PROXY,
            LUAU,
            "vise.ini",
            "plugins/.disabled/vise-menu.asi",
            "scripts/leonida_rebalance.luau",
        ] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::copy(source.join(name), path).unwrap();
        }
        offer.keys = true;
        let luau = required(&root.join(LUAU)).unwrap();
        fs::write(root.join(LUAU), b"local edit").unwrap();
        assert!(plan(&base, &root, &offer, old.clone(), new.clone()).is_err());
        fs::write(root.join(LUAU), luau).unwrap();
        let changes = plan(&base, &root, &offer, old, new.clone()).unwrap();
        assert_eq!(changes.len(), 5);
        for change in &changes {
            assert_ne!(change.path, root.join("vise.ini"));
            assert_ne!(change.path, root.join("scripts/leonida_rebalance.luau"));
        }
        let backup = apply(&root, &offer.installed, &changes, replace).unwrap();
        assert_eq!(local(&root).unwrap(), ("0.6.2".into(), true));
        assert_eq!(
            required(&root.join(CORE)).unwrap(),
            required(&base.join("vise-updates/0.6.2/vise_core.dll")).unwrap()
        );
        assert_eq!(required(&root.join(LUAU)).unwrap(), new[LUAU]);
        assert!(!root.join("plugins/vise-menu.asi").exists());
        assert!(root.join("plugins/.disabled/vise-menu.asi").is_file());
        assert_eq!(proxy(&root).unwrap(), root.join(PROXY));
        for change in changes {
            let rel = change.path.strip_prefix(&root).unwrap();
            assert_eq!(required(&backup.join(rel)).unwrap(), change.before);
            println!("updated {}", rel.display());
        }
    }

    #[test]
    #[ignore = "Live GitHub metadata only"]
    fn live_vise_offer() {
        let fixture = PathBuf::from(std::env::var_os("VODKA_TEST_VISE_DIR").unwrap());
        let offer = check(&fixture.join("userdata"), &fixture.join("installed")).unwrap();
        println!(
            "VISE {} -> {}, compatible={}, update={}",
            offer.installed,
            offer.latest.version,
            offer.compatible,
            offer.baseline.is_some()
        );
        assert!(offer.keys && offer.compatible);
        assert_eq!(
            offer.baseline.is_some(),
            updater::is_newer(&offer.installed, &offer.latest.version)
        );
    }
}
