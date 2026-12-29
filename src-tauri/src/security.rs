use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

pub fn valid_name(s: &str) -> bool {
    if s.is_empty()
        || s.len() > 240
        || s.ends_with([' ', '.'])
        || s == "."
        || s == ".."
        || s.chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return false;
    }
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$")
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}
pub fn sha256(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}
pub fn checksum(s: &str) -> Option<String> {
    let t = s.trim().strip_prefix("sha256:").unwrap_or(s.trim());
    if t.len() == 64 && t.bytes().all(|c| c.is_ascii_hexdigit()) {
        Some(t.to_ascii_lowercase())
    } else {
        None
    }
}
pub fn sums_for(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = checksum(parts.next()?)?;
        let rest = parts.collect::<Vec<_>>().join(" ");
        if rest.trim_start_matches('*') == name {
            Some(hash)
        } else {
            None
        }
    })
}
pub fn reject_reparse(path: &Path) -> Result<()> {
    for p in path.ancestors() {
        if let Ok(m) = fs::symlink_metadata(p) {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if m.file_attributes() & 0x400 != 0 {
                    bail!("Reparse points are not allowed");
                }
            }
            if m.file_type().is_symlink() {
                bail!("Links are not allowed");
            }
        }
    }
    Ok(())
}
pub fn safe_relative(name: &str) -> Result<PathBuf> {
    if name.starts_with(['/', '\\']) || name.contains('\\') {
        bail!("Unsafe archive path");
    }
    let trimmed = name.trim_end_matches('/');
    if trimmed.is_empty() || trimmed.split('/').any(|s| !valid_name(s)) {
        bail!("Unsafe archive path");
    }
    let path = PathBuf::from(trimmed);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        bail!("Unsafe archive path");
    }
    Ok(path)
}
const MAX_FILES: usize = 50_000;
const MAX_BYTES: u64 = 16 * 1024 * 1024 * 1024;
pub fn extract_zip(zip_path: &Path, destination: &Path) -> Result<Vec<String>> {
    if !destination.is_absolute()
        || destination
            .file_name()
            .and_then(|s| s.to_str())
            .is_none_or(|s| !valid_name(s))
    {
        bail!("Choose a new absolute destination folder");
    }
    reject_reparse(destination)?;
    let parent = destination.parent().context("Destination has no parent")?;
    if !parent.is_dir() {
        bail!("Destination parent must exist");
    }
    if destination.exists() {
        bail!("Destination already exists. Choose a new folder");
    }
    let mut archive = zip::ZipArchive::new(File::open(zip_path)?)?;
    if archive.len() > MAX_FILES {
        bail!("Archive exceeds file-count limit");
    }
    let mut total = 0u64;
    let mut names = std::collections::HashSet::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let rel = safe_relative(entry.name())?;
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            bail!("Archive contains a link");
        }
        if !names.insert(rel.to_string_lossy().to_lowercase()) {
            bail!("Archive contains duplicate paths");
        }
        total = total
            .checked_add(entry.size())
            .context("Archive size overflow")?;
        if total > MAX_BYTES {
            bail!("Archive exceeds extraction limit");
        }
    }
    if fs2::available_space(parent)? < total.saturating_add(64 * 1024 * 1024) {
        bail!("Insufficient free space for extraction");
    }
    fs::create_dir(destination)?;
    let result = (|| -> Result<Vec<String>> {
        let mut exes = Vec::new();
        let mut written = 0u64;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            let rel = safe_relative(entry.name())?;
            let out = destination.join(&rel);
            reject_reparse(&out)?;
            if entry.is_dir() {
                fs::create_dir_all(&out)?;
                continue;
            }
            if let Some(p) = out.parent() {
                fs::create_dir_all(p)?;
                reject_reparse(p)?;
            }
            let mut file = OpenOptions::new().write(true).create_new(true).open(&out)?;
            let expected = entry.size();
            let copied = std::io::copy(
                &mut (&mut entry).take(expected.saturating_add(1)),
                &mut file,
            )?;
            written = written.checked_add(copied).context("Extraction overflow")?;
            if copied != expected || written > MAX_BYTES {
                bail!("Archive size mismatch");
            }
            file.flush()?;
            if out
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
            {
                exes.push(out.to_string_lossy().into_owned());
            }
        }
        Ok(exes)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(destination);
    }
    result
}
pub fn executable(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute()
        || !path.is_file()
        || !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
    {
        bail!("Choose an existing absolute .exe file");
    }
    reject_reparse(path)?;
    let canonical = path.canonicalize()?;
    let mut f = File::open(&canonical)?;
    let mut magic = [0; 2];
    f.read_exact(&mut magic)?;
    if magic != *b"MZ" {
        bail!("File is not a Windows executable");
    }
    Ok(canonical)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_traversal_is_rejected_before_creating_destination() {
        use std::io::Write;
        let t = tempfile::tempdir().unwrap();
        let archive = t.path().join("unsafe.zip");
        {
            let f = File::create(&archive).unwrap();
            let mut zip = zip::ZipWriter::new(f);
            zip.start_file("../escape.exe", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"test").unwrap();
            zip.finish().unwrap();
        }
        let dest = t.path().join("new");
        assert!(extract_zip(&archive, &dest).is_err());
        assert!(!dest.exists());
        assert!(!t.path().join("escape.exe").exists());
    }
    #[test]
    fn paths() {
        for n in ["../x", "C:/x", "/x", "a\\b", "a/CON.txt", "a/../x", "x."] {
            assert!(safe_relative(n).is_err(), "{n}");
        }
        assert!(safe_relative("game/bin.exe").is_ok());
    }
    #[test]
    fn hashes() {
        let h = "a".repeat(64);
        assert_eq!(
            sums_for(&format!("{h} *my game.zip"), "my game.zip"),
            Some(h)
        );
        assert!(checksum("bad").is_none());
    }
    #[test]
    fn corruption() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("f");
        fs::write(&p, b"abc").unwrap();
        let a = sha256(&p).unwrap();
        fs::write(&p, b"abd").unwrap();
        assert_ne!(a, sha256(&p).unwrap());
    }
}
