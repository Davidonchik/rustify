//! Shared offline documents in Setup, the player and the CLI.
use ring::digest::{Context, SHA256};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

macro_rules! document {
    ($file:literal) => {
        (
            $file,
            include_str!(concat!("../../../docs/licensing-v1/", $file)),
        )
    };
}

pub const TITLE: &str = "Rustify · MIT + Rustify License v1.0";
pub const DOCUMENTS: &[(&str, &str)] = &[
    ("LICENSE", include_str!("../../../LICENSE")),
    document!("LICENSE.md"),
    document!("BUILD.txt"),
    document!("scope.json"),
    document!("THIRD-PARTY-NOTICES.md"),
    document!("LICENSES/Rustify-MIT.txt"),
    document!("LICENSES/Onest-OFL.txt"),
    document!("LICENSES/rust-glass-MIT.txt"),
    document!("LICENSES/rust-glass-Apache-2.0.txt"),
    document!("LICENSES/SpotiRip-LICENSE.txt"),
    document!("LICENSES/SpotiRip-NOTICE.txt"),
    document!("LICENSES/PlayPlay-NOTICE.md"),
    document!("LICENSES/Readings-NOTICE.md"),
    document!("LICENSES/Rust-guidelines-MIT.txt"),
    document!("LICENSES/Cargo-headers.md"),
    document!("LICENSES/Cargo-inventory.md"),
    document!("LICENSES/Cargo-notices.txt"),
];

fn fingerprint(docs: &[(&str, &str)]) -> String {
    let mut hash = Context::new(&SHA256);
    hash.update(TITLE.as_bytes());
    for (name, body) in docs {
        hash.update(name.as_bytes());
        hash.update(&[0]);
        hash.update(body.replace("\r\n", "\n").as_bytes());
        hash.update(&[0]);
    }
    hash.finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn directory() -> PathBuf {
    crate::user_data::data_dir()
        .join("licenses")
        .join(fingerprint(DOCUMENTS))
}

/// Replace one document atomically so an interrupted export leaves no partial file.
fn save(path: &Path, name: &str, body: &str) -> io::Result<()> {
    let file = path.join(name);
    let parent = file.parent().unwrap();
    std::fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(body.as_bytes())?;
    tmp.persist(file)?;
    Ok(())
}

pub fn export(path: &Path) -> io::Result<()> {
    for &(name, body) in DOCUMENTS {
        save(path, name, body)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_only_writes_documents_and_preserves_existing_user_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        export(dir).unwrap();
        let legacy = dir.join("accepted-v1.0");
        assert!(!legacy.exists());
        std::fs::write(&legacy, "legacy").unwrap();
        export(dir).unwrap();
        assert_eq!(std::fs::read_to_string(legacy).unwrap(), "legacy");
        for &(name, content) in DOCUMENTS {
            assert_eq!(std::fs::read_to_string(dir.join(name)).unwrap(), content);
        }
        assert_eq!(fingerprint(&[("a", "x\r\n")]), fingerprint(&[("a", "x\n")]));
    }
}
