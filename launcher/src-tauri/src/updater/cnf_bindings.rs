//! Pre-0.7.2 CNF launchers skip the new binding files when extracting an update.
//! Repair only the package next to the matching runtime. Never edit custom packs.
use std::{fs, io::Write, path::Path};
use anyhow::{Context, Result, ensure};
use tempfile::NamedTempFile;

macro_rules! binding {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../../../../shaders/replace/", $name)) as &[u8])
    };
}

const BINDINGS: &[(&str, &[u8])] = &[
    binding!("2dc364df5d3278b8.compute.cbvs"),
    binding!("2dc364df5d3278b8.compute.srvs"),
    binding!("2dc364df5d3278b8.compute.tsrvs"),
    binding!("2dc364df5d3278b8.compute.tuavs"),
    binding!("34fb51b8a0312e82.compute.cbvs"),
    binding!("34fb51b8a0312e82.compute.srvs"),
    binding!("34fb51b8a0312e82.compute.tsrvs"),
    binding!("34fb51b8a0312e82.compute.tuavs"),
    binding!("940c2635dc1312f4.compute.cbvs"),
    binding!("940c2635dc1312f4.compute.srvs"),
    binding!("940c2635dc1312f4.compute.tsrvs"),
    binding!("940c2635dc1312f4.compute.tuavs"),
    binding!("f0c91b4d2578f5bf.compute.cbvs"),
    binding!("f0c91b4d2578f5bf.compute.srvs"),
    binding!("f0c91b4d2578f5bf.compute.tsrvs"),
    binding!("f0c91b4d2578f5bf.compute.tuavs"),
];

fn check_pack(dir: &Path) -> Result<Vec<(&'static str, &'static [u8])>> {
    ensure!(crate::save_import::plain_dir(dir), "Missing or redirected shader-replace directory");
    let mut missing = Vec::new();
    for &(name, data) in BINDINGS {
        let path = dir.join(name);
        let shader = path.with_extension("dxil");
        ensure!(crate::save_import::data_file(&shader), "Missing packaged shader {}", shader.display());
        match fs::symlink_metadata(&path) {
            Ok(meta) => ensure!(
                crate::save_import::data_file(&path)
                    && meta.len() == data.len() as u64 && fs::read(&path)? == data,
                "Unexpected shader binding file {name}. Install the complete matching CNF package."
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => missing.push((name, data)),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(missing)
}

fn restore(dir: &Path, same_build: impl FnOnce() -> bool) -> Result<()> {
    let missing = check_pack(dir)?;
    if missing.is_empty() {
        return Ok(());
    }
    ensure!(same_build(), "CNF runtime and launcher differ. Install the complete CNF package.");
    for (name, data) in missing {
        let mut file = NamedTempFile::new_in(dir)?;
        file.write_all(data)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(dir.join(name)).with_context(|| format!("Restoring {name}"))?;
    }
    Ok(())
}

pub(super) fn before_launch(core: &Path, custom: &Path) -> Result<()> {
    if !custom.as_os_str().is_empty() || env!("VODKA_BUILD_ID") == "dev" {
        return Ok(());
    }
    let exe = std::env::current_exe()?;
    let Some(dir) = exe.parent() else { return Ok(()) };
    let packaged = dir.join("vodka.exe");
    if !packaged.is_file() || !same_file::is_same_file(core, &packaged)? {
        return Ok(());
    }
    restore(&dir.join("shader-replace"), || {
        super::installed_build_id(core).as_deref() == Some(env!("VODKA_BUILD_ID"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_updater_can_skip_all_bindings_without_losing_the_pack() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        assert_eq!(BINDINGS.len(), 16);
        assert!(restore(dir, || true).is_err());
        for (name, _) in BINDINGS {
            fs::write(dir.join(name).with_extension("dxil"), b"fixture").unwrap();
        }
        assert!(restore(dir, || false).is_err());
        assert_eq!(check_pack(dir).unwrap().len(), BINDINGS.len());
        restore(dir, || true).unwrap();
        assert!(check_pack(dir).unwrap().is_empty());
        restore(dir, || panic!("complete installs do not need repair")).unwrap();
        let custom = dir.join(BINDINGS[0].0);
        fs::write(&custom, b"custom").unwrap();
        let gap = dir.join(BINDINGS[1].0);
        fs::remove_file(&gap).unwrap();
        assert!(restore(dir, || true).is_err());
        assert!(!gap.exists());
        assert_eq!(fs::read(custom).unwrap(), b"custom");
    }
}
