mod catalog;
mod db;
mod downloads;
mod platform;
mod security;

use anyhow::{bail, Context, Result};
use catalog::{Catalog, Project};
use db::Db;
use downloads::{Job, Manager};
use platform::{Installed, Settings};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::{AppHandle, Emitter, Manager as TauriManager, State};
use tauri_plugin_notification::NotificationExt;

struct App {
    db: Arc<Db>,
    downloads: Arc<Manager>,
    refresh_lock: tokio::sync::Mutex<()>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    catalog: Catalog,
    installed: Vec<Installed>,
    downloads: Vec<Job>,
    favorites: Vec<String>,
    settings: Settings,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn settings(app: &App) -> Result<Settings> {
    Ok(app.db.get("settings", "main")?.unwrap_or_default())
}
fn cached(app: &App) -> Result<Catalog> {
    Ok(app.db.get("catalog", "current")?.unwrap_or_default())
}
fn project(app: &App, repo: &str) -> Result<Project> {
    cached(app)?
        .projects
        .into_iter()
        .find(|p| p.repo.eq_ignore_ascii_case(repo))
        .context("Unknown project")
}
fn installed(app: &App, catalog: &Catalog) -> Result<Vec<Installed>> {
    let mut list: Vec<Installed> = app.db.all("installed")?;
    list.extend(
        platform::detect(&catalog.projects)
            .into_iter()
            .filter(|r| !list.iter().any(|x| x.repo.eq_ignore_ascii_case(&r.repo)))
            .collect::<Vec<_>>(),
    );
    for i in &mut list {
        if let Some(last) = app.db.get::<String>("launches", &i.id)? {
            i.last_launch = Some(last);
        }
    }
    Ok(list)
}
fn find_installed(app: &App, id: &str) -> Result<Installed> {
    installed(app, &cached(app)?)?
        .into_iter()
        .find(|i| i.id == id)
        .context("Unknown installation")
}
fn snapshot(app: &App) -> Result<Snapshot> {
    let catalog = cached(app)?;
    let installed = installed(app, &catalog)?;
    Ok(Snapshot {
        catalog,
        installed,
        downloads: app.db.all("downloads")?,
        favorites: app.db.all("favorites")?,
        settings: settings(app)?,
    })
}
async fn refresh_inner(app: &App, handle: &AppHandle) -> Result<()> {
    let _lock = app.refresh_lock.lock().await;
    let old = cached(app)?;
    let s = settings(app)?;
    match catalog::refresh(&app.downloads.client, old.clone(), s.show_prerelease).await {
        Ok(new) => {
            if s.startup_check {
                if let Ok(items) = installed(app, &new) {
                    for i in items {
                        if new.projects.iter().any(|p| {
                            p.repo.eq_ignore_ascii_case(&i.repo)
                                && (!p.pre || s.show_prerelease)
                                && catalog::newer(&p.version, &i.version)
                        }) && !old.projects.iter().any(|p| {
                            p.repo.eq_ignore_ascii_case(&i.repo)
                                && catalog::newer(&p.version, &i.version)
                        }) {
                            let _ = handle
                                .notification()
                                .builder()
                                .title("Chandan Labs update available")
                                .body(format!("An update is available for {}.", i.name))
                                .show();
                        }
                    }
                }
            }
            app.db.put("catalog", "current", &new)?;
            Ok(())
        }
        Err(e) => {
            let mut old = old;
            for p in &mut old.projects {
                if p.verified_at.is_some() {
                    p.visibility = "cached public".into();
                }
            }
            old.warning = Some(format!(
                "Refresh unavailable. Showing cached information. {e}"
            ));
            app.db.put("catalog", "current", &old)?;
            Err(e)
        }
    }
}
#[tauri::command]
fn get_snapshot(app: State<'_, App>) -> Result<Snapshot, String> {
    snapshot(&app).map_err(err)
}
#[tauri::command]
async fn refresh_catalog(app: State<'_, App>, handle: AppHandle) -> Result<Snapshot, String> {
    let _ = refresh_inner(&app, &handle).await;
    snapshot(&app).map_err(err)
}
#[tauri::command]
async fn verify_project(app: State<'_, App>, repo: String) -> Result<(), String> {
    let _lock = app.refresh_lock.lock().await;
    let mut listing = cached(&app).map_err(err)?;
    let p = listing
        .projects
        .iter_mut()
        .find(|p| p.repo.eq_ignore_ascii_case(&repo))
        .ok_or_else(|| "Unknown project".to_string())?;
    let include_pre = settings(&app).map_err(err)?.show_prerelease;
    let fresh = catalog::inspect(&app.downloads.client, p.clone(), include_pre)
        .await
        .map_err(err)?;
    let has_release = !fresh.assets.is_empty();
    *p = fresh;
    app.db.put("catalog", "current", &listing).map_err(err)?;
    if !has_release {
        return Err("No eligible release. Enable Show prereleases in Settings if needed.".into());
    }
    Ok(())
}
#[tauri::command]
fn set_favorite(app: State<'_, App>, repo: String, value: bool) -> Result<(), String> {
    project(&app, &repo).map_err(err)?;
    if value {
        app.db.put("favorites", &repo, &repo).map_err(err)
    } else {
        app.db.delete("favorites", &repo).map_err(err)
    }
}
#[tauri::command]
fn save_settings(app: State<'_, App>, value: Settings) -> Result<(), String> {
    if !["dark", "light"].contains(&value.theme.as_str()) || value.bandwidth_kib > 1_000_000 {
        return Err("Invalid settings".into());
    }
    for path in [&value.downloads, &value.apps, &value.games] {
        if !Path::new(path).is_absolute() {
            return Err("Library paths must be absolute".into());
        }
        security::reject_reparse(Path::new(path)).map_err(err)?;
    }
    if settings(&app).map_err(err)?.start_with_windows != value.start_with_windows {
        platform::startup(value.start_with_windows).map_err(err)?;
    }
    app.db.put("settings", "main", &value).map_err(err)
}
#[tauri::command]
async fn queue_download(app: State<'_, App>, repo: String, asset_id: u64) -> Result<Job, String> {
    let p = project(&app, &repo).map_err(err)?;
    let s = settings(&app).map_err(err)?;
    app.downloads
        .enqueue(
            p,
            asset_id,
            PathBuf::from(s.downloads),
            s.bandwidth_kib * 1024,
        )
        .await
        .map_err(err)
}
#[tauri::command]
fn download_action(app: State<'_, App>, id: String, action: String) -> Result<(), String> {
    match action.as_str() {
        "pause" => app.downloads.stop(&id, false),
        "cancel" => app.downloads.stop(&id, true),
        "resume" => app
            .downloads
            .start(id, settings(&app).map_err(err)?.bandwidth_kib * 1024),
        _ => Err(anyhow::anyhow!("Unknown action")),
    }
    .map_err(err)
}
fn verified_job(app: &App, id: &str) -> Result<Job> {
    let j: Job = app.db.get("downloads", id)?.context("Unknown download")?;
    if j.state != "complete" {
        bail!("Download is incomplete");
    }
    let path = Path::new(&j.path);
    security::reject_reparse(path)?;
    if security::sha256(path)? != *j.sha256.as_ref().context("Missing local digest")? {
        bail!("Downloaded file changed. Download it again");
    }
    Ok(j)
}
#[tauri::command]
fn run_installer(
    app: State<'_, App>,
    handle: AppHandle,
    id: String,
    approved: bool,
    risk_accepted: bool,
) -> Result<(), String> {
    (|| -> Result<()> {
        if !approved {
            bail!("Installation requires explicit approval");
        }
        let j = verified_job(&app, &id)?;
        let path = Path::new(&j.path);
        let sig = platform::signature(path, &j.asset.name);
        if !matches!(sig.as_str(), "Valid" | "NotSigned" | "unknown") {
            bail!("Invalid publisher signature: {sig}");
        }
        if (j.integrity != "verified" || sig != "Valid") && !risk_accepted {
            bail!("Acknowledge the unsigned or unverified package first");
        }
        if j.repo.eq_ignore_ascii_case("ChandanLabsDesktop") {
            if !catalog::newer(&j.tag, env!("CARGO_PKG_VERSION")) {
                bail!("The launcher can only install a newer version");
            }
            if !j.asset.name.to_ascii_lowercase().ends_with(".exe") {
                bail!("The launcher update must be an executable installer");
            }
            platform::prepare_self_update(path, j.sha256.as_ref().context("Missing digest")?)?;
            handle.exit(0);
            return Ok(());
        }
        platform::installer(path)
    })()
    .map_err(err)
}
#[tauri::command]
fn extract_package(
    app: State<'_, App>,
    id: String,
    destination: String,
    approved: bool,
    risk_accepted: bool,
) -> Result<Installed, String> {
    (|| -> Result<Installed> {
        if !approved {
            bail!("Extraction requires explicit approval");
        }
        let j = verified_job(&app, &id)?;
        if j.integrity != "verified" && !risk_accepted {
            bail!("Acknowledge the missing checksum first");
        }
        if !j.asset.name.to_ascii_lowercase().ends_with(".zip") {
            bail!("Not a ZIP package");
        }
        let p = project(&app, &j.repo)?;
        let dest = PathBuf::from(destination);
        if let Some(parent) = dest.parent() {
            security::reject_reparse(parent)?;
            std::fs::create_dir_all(parent)?;
            security::reject_reparse(parent)?;
        }
        let exes = security::extract_zip(Path::new(&j.path), &dest)?;
        let i = Installed {
            id: uuid::Uuid::new_v4().to_string(),
            repo: p.repo,
            name: p.name,
            version: j.tag.trim_start_matches('v').into(),
            kind: p.kind,
            location: dest.to_string_lossy().into_owned(),
            exe: if exes.len() == 1 {
                Some(exes[0].clone())
            } else {
                None
            },
            source: "managed".into(),
            size: None,
            last_launch: None,
        };
        app.db.put("installed", &i.id, &i)?;
        Ok(i)
    })()
    .map_err(err)
}
#[tauri::command]
fn import_app(
    app: State<'_, App>,
    repo: String,
    path: String,
    version: String,
    confirmed: bool,
) -> Result<Installed, String> {
    (|| -> Result<Installed> {
        if !confirmed {
            bail!("Import requires confirmation");
        }
        let p = project(&app, &repo)?;
        let i = platform::import(&p, Path::new(&path), version)?;
        app.db.put("installed", &i.id, &i)?;
        Ok(i)
    })()
    .map_err(err)
}
#[tauri::command]
fn set_executable(app: State<'_, App>, id: String, path: String) -> Result<(), String> {
    (|| -> Result<()> {
        let mut i = find_installed(&app, &id)?;
        if i.source == "registry" {
            bail!("Import this executable manually");
        }
        let exe = security::executable(Path::new(&path))?;
        let root = Path::new(&i.location).canonicalize()?;
        if !exe.starts_with(root) {
            bail!("Executable must be inside the installation folder");
        }
        i.exe = Some(path);
        app.db.put("installed", &id, &i)
    })()
    .map_err(err)
}
#[tauri::command]
fn launch_app(app: State<'_, App>, id: String) -> Result<(), String> {
    (|| -> Result<()> {
        let i = find_installed(&app, &id)?;
        platform::launch(Path::new(
            i.exe.as_ref().context("Select an executable first")?,
        ))?;
        app.db.put("launches", &id, &catalog::now())
    })()
    .map_err(err)
}
#[tauri::command]
fn create_shortcut(app: State<'_, App>, id: String, start_menu: bool) -> Result<(), String> {
    (|| -> Result<()> { platform::shortcut(&find_installed(&app, &id)?, start_menu) })()
        .map_err(err)
}
#[tauri::command]
fn open_location(app: State<'_, App>, id: String) -> Result<(), String> {
    (|| -> Result<()> { platform::open_folder(Path::new(&find_installed(&app, &id)?.location)) })()
        .map_err(err)
}
#[tauri::command]
fn forget_app(app: State<'_, App>, id: String, confirmed: bool) -> Result<(), String> {
    (|| -> Result<()> {
        if !confirmed {
            bail!("Confirmation required");
        }
        let i = find_installed(&app, &id)?;
        if i.source == "registry" {
            bail!("Use Windows Installed apps to uninstall this product");
        }
        app.db.delete("installed", &id)?;
        app.db.delete("launches", &id)
    })()
    .map_err(err)
}
#[tauri::command]
fn delete_download(app: State<'_, App>, id: String, confirmed: bool) -> Result<(), String> {
    (|| -> Result<()> {
        if !confirmed {
            bail!("Confirmation required");
        }
        let mut j: Job = app.db.get("downloads", &id)?.context("Unknown download")?;
        if !matches!(
            j.state.as_str(),
            "complete" | "failed" | "cancelled" | "paused"
        ) {
            bail!("Stop the download first");
        }
        let path = Path::new(&j.path);
        if path.file_name().and_then(|s| s.to_str()) != Some(&j.asset.name)
            || path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                != Some(&j.id)
        {
            bail!("Invalid cache path");
        }
        security::reject_reparse(path)?;
        if path.exists() {
            if j.sha256.as_ref() != Some(&security::sha256(path)?) {
                bail!("File changed. Remove it manually");
            }
            std::fs::remove_file(path)?;
        }
        let part = PathBuf::from(format!("{}.part", j.path));
        security::reject_reparse(&part)?;
        if part.exists() {
            std::fs::remove_file(part)?;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
        j.state = "removed".into();
        j.bytes = 0;
        app.db.put("downloads", &id, &j)
    })()
    .map_err(err)
}
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    (|| -> Result<()> {
        let u = url::Url::parse(&url)?;
        if u.scheme() != "https"
            || u.host_str() != Some("github.com")
            || !u
                .path()
                .to_ascii_lowercase()
                .starts_with("/usernotfound444/")
            || !u.username().is_empty()
        {
            bail!("Untrusted link");
        }
        std::process::Command::new("explorer.exe")
            .arg(url)
            .spawn()?;
        Ok(())
    })()
    .map_err(err)
}
#[tauri::command]
fn storage_info(app: State<'_, App>) -> Result<serde_json::Value, String> {
    (|| -> Result<serde_json::Value> { let s=settings(&app)?; let root=PathBuf::from(&s.downloads); let mut parent=root.as_path();
        while !parent.exists() { parent=parent.parent().context("No available drive")?; }
        let jobs:Vec<Job>=app.db.all("downloads")?; let items=installed(&app,&cached(&app)?)?;
        Ok(serde_json::json!({"free":fs2::available_space(parent)?,"total":fs2::total_space(parent)?,"downloads":jobs.iter().filter(|j|j.state=="complete").map(|j|j.bytes).sum::<u64>(),"games":items.iter().filter(|i|i.kind=="game").filter_map(|i|i.size).sum::<u64>(),"apps":items.iter().filter(|i|i.kind!="game").filter_map(|i|i.size).sum::<u64>()}))
    })().map_err(err)
}
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = Arc::new(Db::open(&dir.join("library.sqlite3"))?);
            let mut listing: Catalog = db.get("catalog", "current")?.unwrap_or_default();
            for p in catalog::bundled_projects()? {
                if !listing
                    .projects
                    .iter()
                    .any(|old| old.repo.eq_ignore_ascii_case(&p.repo))
                {
                    listing.projects.push(p);
                }
            }
            db.put("catalog", "current", &listing)?;
            let downloads = Arc::new(Manager::new(db.clone(), catalog::client()?));
            downloads.recover()?;
            app.manage(App {
                db,
                downloads,
                refresh_lock: tokio::sync::Mutex::new(()),
            });
            let show = tauri::menu::MenuItem::with_id(
                app,
                "show",
                "Open Chandan Labs Desktop",
                true,
                None::<&str>,
            )?;
            let quit = tauri::menu::MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = tauri::menu::Menu::with_items(app, &[&show, &quit])?;
            let mut tray = tauri::tray::TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Chandan Labs Desktop");
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|app, event| match event.id.as_ref() {
                "show" => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                "quit" => app.exit(0),
                _ => (),
            })
            .build(app)?;
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let state = handle.state::<App>();
                    let _ = refresh_inner(&state, &handle).await;
                    drop(state);
                    let _ = handle.emit("catalog-refreshed", ());
                    tokio::time::sleep(std::time::Duration::from_secs(1800)).await;
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            refresh_catalog,
            verify_project,
            set_favorite,
            save_settings,
            queue_download,
            download_action,
            run_installer,
            extract_package,
            import_app,
            set_executable,
            launch_app,
            create_shortcut,
            open_location,
            forget_app,
            delete_download,
            open_link,
            storage_info
        ])
        .run(tauri::generate_context!())
        .expect("error running Chandan Labs Desktop");
}
