use crate::{catalog::Project, security};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use winreg::{enums::*, RegKey};

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub repo: String,
    pub name: String,
    pub version: String,
    pub kind: String,
    pub location: String,
    pub exe: Option<String>,
    pub source: String,
    pub size: Option<u64>,
    pub last_launch: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: String,
    pub downloads: String,
    pub apps: String,
    pub games: String,
    pub startup_check: bool,
    pub show_prerelease: bool,
    pub start_with_windows: bool,
    pub bandwidth_kib: u64,
}
impl Default for Settings {
    fn default() -> Self {
        let root = if Path::new("D:\\").is_dir() {
            PathBuf::from("D:\\ChandanLabs")
        } else {
            dirs::data_local_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("ChandanLabs")
        };
        Self {
            theme: "dark".into(),
            downloads: root.join("Downloads").to_string_lossy().into_owned(),
            apps: root.join("Apps").to_string_lossy().into_owned(),
            games: root.join("Games").to_string_lossy().into_owned(),
            startup_check: true,
            show_prerelease: false,
            start_with_windows: false,
            bandwidth_kib: 0,
        }
    }
}
fn hidden_powershell(script: &str) -> Command {
    let mut c = Command::new("powershell.exe");
    c.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        script,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
pub fn signature(path: &Path, name: &str) -> String {
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if !ext.eq_ignore_ascii_case("exe") && !ext.eq_ignore_ascii_case("msi") {
        return "not applicable".into();
    }
    let out=hidden_powershell("$s=Get-AuthenticodeSignature -LiteralPath $env:CHANDAN_FILE; if ($s) { [Console]::Write($s.Status.ToString()) }")
        .env("CHANDAN_FILE",path).output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => "unknown".into(),
    }
}
pub fn detect(projects: &[Project]) -> Vec<Installed> {
    let mut out = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let root = RegKey::predef(hive);
            let Ok(key) = root.open_subkey_with_flags(
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | view,
            ) else {
                continue;
            };
            for sub in key.enum_keys().flatten() {
                let Ok(k) = key.open_subkey(&sub) else {
                    continue;
                };
                let name: String = k.get_value("DisplayName").unwrap_or_default();
                let publisher: String = k.get_value("Publisher").unwrap_or_default();
                if !publisher.eq_ignore_ascii_case("Chandan Labs") {
                    continue;
                }
                let Some(p) = projects.iter().find(|p| p.name.eq_ignore_ascii_case(&name)) else {
                    continue;
                };
                if out
                    .iter()
                    .any(|i: &Installed| i.repo.eq_ignore_ascii_case(&p.repo))
                {
                    continue;
                }
                let location: String = k.get_value("InstallLocation").unwrap_or_default();
                let icon: String = k.get_value("DisplayIcon").unwrap_or_default();
                let raw = icon.trim().trim_end_matches(",0").trim_matches('"');
                let candidate = PathBuf::from(raw);
                let exe = if security::executable(&candidate).is_ok()
                    && !location.is_empty()
                    && candidate.starts_with(&location)
                {
                    Some(candidate.to_string_lossy().into_owned())
                } else {
                    None
                };
                let version: String = k.get_value("DisplayVersion").unwrap_or_default();
                let size: Option<u32> = k.get_value("EstimatedSize").ok();
                out.push(Installed {
                    id: format!("registry:{}", p.repo.to_lowercase()),
                    repo: p.repo.clone(),
                    name,
                    version,
                    kind: p.kind.clone(),
                    location,
                    exe,
                    source: "registry".into(),
                    size: size.map(|x| x as u64 * 1024),
                    last_launch: None,
                });
            }
        }
    }
    out
}
pub fn import(project: &Project, path: &Path, version: String) -> Result<Installed> {
    security::executable(path)?;
    Ok(Installed {
        id: uuid::Uuid::new_v4().to_string(),
        repo: project.repo.clone(),
        name: project.name.clone(),
        version,
        kind: project.kind.clone(),
        location: path
            .parent()
            .context("Executable has no parent")?
            .to_string_lossy()
            .into_owned(),
        exe: Some(path.to_string_lossy().into_owned()),
        source: "manual".into(),
        size: None,
        last_launch: None,
    })
}
pub fn launch(path: &Path) -> Result<()> {
    security::executable(path)?;
    Command::new(path)
        .current_dir(path.parent().context("No parent directory")?)
        .spawn()?;
    Ok(())
}
pub fn installer(path: &Path) -> Result<()> {
    if !path.is_absolute() || !path.is_file() {
        bail!("Installer is missing");
    }
    security::reject_reparse(path)?;
    match path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("exe") => {
            security::executable(path)?;
            Command::new(path).spawn()?;
        }
        Some("msi") => {
            Command::new("msiexec.exe").arg("/i").arg(path).spawn()?;
        }
        _ => bail!("Unsupported installer type"),
    }
    Ok(())
}
pub fn prepare_self_update(path: &Path, hash: &str) -> Result<()> {
    security::executable(path)?;
    if security::checksum(hash).is_none() {
        bail!("Invalid installer digest");
    }
    // The fixed helper waits for this process to exit, then verifies the file again.
    // The user has already approved this specific installer in the launcher.
    let script = "$ErrorActionPreference='Stop'; $p=Get-Process -Id ([int]$env:CHANDAN_PID) -ErrorAction SilentlyContinue; if ($p) { $p | Wait-Process }; $h=(Get-FileHash -LiteralPath $env:CHANDAN_INSTALLER -Algorithm SHA256).Hash.ToLowerInvariant(); if ($h -ne $env:CHANDAN_HASH) { exit 1 }; Start-Process -FilePath $env:CHANDAN_INSTALLER";
    hidden_powershell(script)
        .env("CHANDAN_PID", std::process::id().to_string())
        .env("CHANDAN_INSTALLER", path)
        .env("CHANDAN_HASH", hash)
        .spawn()?;
    Ok(())
}
pub fn open_folder(path: &Path) -> Result<()> {
    if !path.is_absolute() || !path.is_dir() {
        bail!("Folder is unavailable");
    }
    Command::new("explorer.exe").arg(path).spawn()?;
    Ok(())
}
pub fn shortcut(item: &Installed, start_menu: bool) -> Result<()> {
    let exe = PathBuf::from(item.exe.as_ref().context("No validated executable")?);
    security::executable(&exe)?;
    if !security::valid_name(&item.name) {
        bail!("Invalid shortcut name");
    }
    let base = if start_menu {
        dirs::data_local_dir()
            .and_then(|_| std::env::var_os("APPDATA").map(PathBuf::from))
            .context("AppData unavailable")?
            .join("Microsoft\\Windows\\Start Menu\\Programs")
    } else {
        dirs::desktop_dir().context("Desktop unavailable")?
    };
    let link = base.join(format!("{}.lnk", item.name));
    if link.exists() {
        bail!("Shortcut already exists");
    }
    let script="$w=New-Object -ComObject WScript.Shell; $s=$w.CreateShortcut($env:CHANDAN_LINK); $s.TargetPath=$env:CHANDAN_EXE; $s.WorkingDirectory=[IO.Path]::GetDirectoryName($env:CHANDAN_EXE); $s.Save()";
    let status = hidden_powershell(script)
        .env("CHANDAN_LINK", link)
        .env("CHANDAN_EXE", exe)
        .status()?;
    if !status.success() {
        bail!("Could not create shortcut");
    }
    Ok(())
}
pub fn startup(enabled: bool) -> Result<()> {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = root.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")?;
    if enabled {
        let exe = std::env::current_exe()?;
        key.set_value("ChandanLabsDesktop", &format!("\"{}\"", exe.display()))?;
    } else {
        match key.delete_value("ChandanLabsDesktop") {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_requires_real_executable() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("fake.exe");
        std::fs::write(&p, b"not exe").unwrap();
        assert!(security::executable(&p).is_err());
    }
}
