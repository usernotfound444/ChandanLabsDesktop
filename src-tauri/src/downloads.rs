use crate::{
    catalog::{self, Asset, Project},
    db::Db,
    security,
};
use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use reqwest::{header, Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub repo: String,
    pub title: String,
    pub tag: String,
    pub asset: Asset,
    pub path: String,
    pub state: String,
    pub bytes: u64,
    pub speed: u64,
    pub error: Option<String>,
    pub sha256: Option<String>,
    pub integrity: String,
    pub signature: String,
    pub expected: Option<String>,
    pub etag: Option<String>,
    pub created_at: String,
}
pub struct Manager {
    pub db: Arc<Db>,
    pub client: Client,
    controls: Mutex<HashMap<String, Arc<AtomicU8>>>,
    slots: Arc<tokio::sync::Semaphore>,
}
impl Manager {
    pub fn new(db: Arc<Db>, client: Client) -> Self {
        Self {
            db,
            client,
            controls: Mutex::new(HashMap::new()),
            slots: Arc::new(tokio::sync::Semaphore::new(2)),
        }
    }
    pub fn recover(&self) -> Result<()> {
        for mut j in self.db.all::<Job>("downloads")? {
            if matches!(j.state.as_str(), "queued" | "downloading" | "verifying") {
                j.state = "paused".into();
                j.speed = 0;
                self.save(&j)?;
            }
        }
        Ok(())
    }
    fn save(&self, j: &Job) -> Result<()> {
        self.db.put("downloads", &j.id, j)
    }
    pub async fn enqueue(
        self: &Arc<Self>,
        p: Project,
        asset_id: u64,
        base: PathBuf,
        limit: u64,
    ) -> Result<Job> {
        let fresh = catalog::inspect(&self.client, p.clone(), p.pre)
            .await
            .context("Could not verify the public release")?;
        if fresh.release_tag != p.release_tag {
            bail!("Release changed. Refresh the catalog");
        }
        let a = fresh
            .assets
            .iter()
            .find(|a| a.id == asset_id)
            .context("Asset no longer belongs to this release")?
            .clone();
        if !catalog::asset_url_valid(&fresh.repo, &fresh.release_tag, &a)
            || !security::valid_name(&a.name)
        {
            bail!("Invalid release asset");
        }
        if !matches!(
            std::path::Path::new(&a.name)
                .extension()
                .and_then(|x| x.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("exe" | "msi" | "zip")
        ) {
            bail!("Unsupported package type");
        }
        for old in self.db.all::<Job>("downloads")? {
            if old.asset.id == a.id && old.state == "complete" && PathBuf::from(&old.path).is_file()
            {
                return Ok(old);
            }
        }
        if !base.is_absolute() {
            bail!("Download location must be absolute");
        }
        std::fs::create_dir_all(&base)?;
        security::reject_reparse(&base)?;
        if fs2::available_space(&base)? < a.size.saturating_add(16 * 1024 * 1024) {
            bail!("Insufficient download space");
        }
        let id = Uuid::new_v4().to_string();
        let dir = base.join(&id);
        std::fs::create_dir(&dir)?;
        let path = dir.join(&a.name).to_string_lossy().into_owned();
        let mut j = Job {
            id,
            repo: fresh.repo.clone(),
            title: fresh.name,
            tag: fresh.release_tag.clone(),
            asset: a,
            path,
            state: "queued".into(),
            bytes: 0,
            speed: 0,
            error: None,
            sha256: None,
            integrity: "pending".into(),
            signature: "unknown".into(),
            expected: None,
            etag: None,
            created_at: catalog::now(),
        };
        // Published checksum files are accepted only from this exact public release.
        if let Some(sums) = fresh.assets.iter().find(|x| {
            x.name.eq_ignore_ascii_case("SHA256SUMS.txt")
                && catalog::asset_url_valid(&fresh.repo, &fresh.release_tag, x)
        }) {
            if sums.size <= 1024 * 1024 {
                if let Ok(r) = self.client.get(&sums.url).send().await {
                    if r.status().is_success() {
                        if let Ok(t) = r.text().await {
                            j.expected = security::sums_for(&t, &j.asset.name);
                        }
                    }
                }
            }
        }
        self.save(&j)?;
        self.start(j.id.clone(), limit)?;
        Ok(j)
    }
    pub fn start(self: &Arc<Self>, id: String, limit: u64) -> Result<()> {
        let mut controls = self.controls.lock().unwrap();
        if controls.contains_key(&id) {
            bail!("Download is already active");
        }
        let mut j: Job = self.db.get("downloads", &id)?.context("Unknown download")?;
        if !matches!(j.state.as_str(), "queued" | "paused" | "failed") {
            bail!("Download cannot be resumed");
        }
        j.state = "queued".into();
        j.error = None;
        self.save(&j)?;
        let control = Arc::new(AtomicU8::new(0));
        controls.insert(id.clone(), control.clone());
        drop(controls);
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            let _slot = me.slots.clone().acquire_owned().await;
            let mut result = me.transfer(&mut j, &control, limit).await;
            for delay in [2, 5] {
                if result.is_ok() || control.load(Ordering::Relaxed) != 0 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
                result = me.transfer(&mut j, &control, limit).await;
            }
            if let Err(e) = result {
                j.state = if control.load(Ordering::Relaxed) == 1 {
                    "paused"
                } else if control.load(Ordering::Relaxed) == 2 {
                    "cancelled"
                } else {
                    "failed"
                }
                .into();
                j.error = Some(e.to_string());
                j.speed = 0;
                if j.state == "cancelled" {
                    let _ = tokio::fs::remove_file(format!("{}.part", j.path)).await;
                    j.bytes = 0;
                    j.error = None;
                }
            }
            let _ = me.save(&j);
            me.controls.lock().unwrap().remove(&id);
        });
        Ok(())
    }
    pub fn stop(&self, id: &str, cancel: bool) -> Result<()> {
        if let Some(c) = self.controls.lock().unwrap().get(id) {
            c.store(if cancel { 2 } else { 1 }, Ordering::Relaxed);
            return Ok(());
        }
        let mut j: Job = self.db.get("downloads", id)?.context("Unknown download")?;
        if cancel && matches!(j.state.as_str(), "paused" | "failed" | "queued") {
            j.state = "cancelled".into();
            j.bytes = 0;
            let _ = std::fs::remove_file(format!("{}.part", j.path));
            self.save(&j)?;
        }
        Ok(())
    }
    async fn transfer(&self, j: &mut Job, control: &AtomicU8, limit: u64) -> Result<()> {
        if control.load(Ordering::Relaxed) != 0 {
            bail!("Stopped");
        }
        if !catalog::asset_url_valid(&j.repo, &j.tag, &j.asset) {
            bail!("Invalid stored asset identity");
        }
        let path = PathBuf::from(&j.path);
        security::reject_reparse(&path)?;
        let part = PathBuf::from(format!("{}.part", j.path));
        security::reject_reparse(&part)?;
        let mut offset = tokio::fs::metadata(&part)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if offset > j.asset.size || (offset > 0 && j.etag.is_none()) {
            offset = 0;
        }
        let mut req = self.client.get(&j.asset.url);
        if offset > 0 {
            req = req.header(header::RANGE, format!("bytes={offset}-"));
            if let Some(e) = &j.etag {
                req = req.header(header::IF_RANGE, e);
            }
        }
        let response = req.send().await?.error_for_status()?;
        let response = if offset > 0 && response.status() != StatusCode::PARTIAL_CONTENT {
            offset = 0;
            response
        } else {
            response
        };
        if offset > 0
            && !response
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|h| h.to_str().ok())
                .is_some_and(|v| v.starts_with(&format!("bytes {offset}-")))
        {
            bail!("Invalid resume response");
        }
        j.etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(String::from);
        let mut opts = tokio::fs::OpenOptions::new();
        opts.create(true).write(true);
        if offset == 0 {
            opts.truncate(true);
        } else {
            opts.append(true);
        }
        let mut file = opts.open(&part).await?;
        j.state = "downloading".into();
        j.bytes = offset;
        self.save(j)?;
        let start = Instant::now();
        let mut last = Instant::now();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            if control.load(Ordering::Relaxed) != 0 {
                file.flush().await?;
                bail!("Stopped");
            }
            let chunk = chunk?;
            j.bytes = j.bytes.saturating_add(chunk.len() as u64);
            if j.bytes > j.asset.size {
                bail!("Download exceeds published size");
            }
            file.write_all(&chunk).await?;
            if limit > 0 {
                let expected =
                    std::time::Duration::from_secs_f64((j.bytes - offset) as f64 / limit as f64);
                if let Some(wait) = expected.checked_sub(start.elapsed()) {
                    tokio::time::sleep(wait).await;
                }
            }
            if last.elapsed().as_millis() > 400 {
                j.speed = ((j.bytes - offset) as f64 / start.elapsed().as_secs_f64()) as u64;
                self.save(j)?;
                last = Instant::now();
            }
        }
        file.flush().await?;
        drop(file);
        if j.bytes != j.asset.size {
            bail!("Download size differs from GitHub asset size");
        }
        j.state = "verifying".into();
        j.speed = 0;
        self.save(j)?;
        let hash = security::sha256(&part)?;
        for expected in [
            j.expected.clone(),
            j.asset.digest.as_deref().and_then(security::checksum),
        ]
        .into_iter()
        .flatten()
        {
            if hash != expected {
                let _ = tokio::fs::remove_file(&part).await;
                bail!("SHA-256 mismatch. Download rejected");
            }
        }
        if j.asset.digest.is_some()
            && j.asset
                .digest
                .as_deref()
                .and_then(security::checksum)
                .is_none()
        {
            bail!("Unsupported GitHub asset digest");
        }
        j.integrity = if j.expected.is_some() || j.asset.digest.is_some() {
            "verified"
        } else {
            "no published checksum"
        }
        .into();
        j.sha256 = Some(hash);
        if path.exists() {
            bail!("Download destination already exists");
        }
        tokio::fs::rename(&part, &path).await?;
        j.signature = crate::platform::signature(&path, &j.asset.name);
        j.state = "complete".into();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_jobs_recover_paused() {
        let t = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(&t.path().join("db")).unwrap());
        let j = Job {
            id: "1".into(),
            repo: "r".into(),
            title: "r".into(),
            tag: "v1".into(),
            asset: Asset::default(),
            path: "p".into(),
            state: "downloading".into(),
            bytes: 1,
            speed: 1,
            error: None,
            sha256: None,
            integrity: "pending".into(),
            signature: "unknown".into(),
            expected: None,
            etag: None,
            created_at: "".into(),
        };
        db.put("downloads", "1", &j).unwrap();
        let m = Manager::new(db.clone(), catalog::client().unwrap());
        m.recover().unwrap();
        assert_eq!(
            db.get::<Job>("downloads", "1").unwrap().unwrap().state,
            "paused"
        );
    }
}
