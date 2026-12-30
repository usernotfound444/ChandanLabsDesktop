use anyhow::{bail, Context, Result};
use chrono::Utc;
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const OWNER: &str = "usernotfound444";
const CATALOG: &str =
    "https://raw.githubusercontent.com/usernotfound444/ChandanLabs/catalog-data/catalog.json";

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub repo: String,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub desc: String,
    pub features: Vec<String>,
    pub limits: String,
    pub screenshot: Option<String>,
    pub branch: Option<String>,
    pub visibility: String,
    pub version: String,
    pub release_tag: String,
    pub pre: bool,
    pub release_url: Option<String>,
    pub notes: String,
    pub assets: Vec<Asset>,
    pub verified_at: Option<String>,
    pub published_at: Option<String>,
    pub updated_at: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Asset {
    pub id: u64,
    pub name: String,
    pub url: String,
    pub size: u64,
    pub digest: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Catalog {
    pub projects: Vec<Project>,
    pub checked_at: Option<String>,
    pub warning: Option<String>,
}
#[derive(Deserialize)]
struct Source {
    schema: u32,
    projects: Vec<Project>,
}
#[derive(Deserialize)]
struct Repo {
    name: String,
    description: Option<String>,
    private: bool,
    visibility: Option<String>,
    default_branch: String,
    updated_at: Option<String>,
    owner: Owner,
}
#[derive(Deserialize)]
struct Owner {
    login: String,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    prerelease: bool,
    draft: bool,
    html_url: String,
    body: Option<String>,
    published_at: Option<String>,
    assets: Vec<ApiAsset>,
}
#[derive(Deserialize)]
struct ApiAsset {
    id: u64,
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

pub fn now() -> String {
    Utc::now().to_rfc3339()
}
pub fn valid_repo(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        && s != "."
        && s != ".."
}
pub fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent("ChandanLabsDesktop/1.0.2")
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            let u = a.url();
            let allowed = matches!(
                u.host_str(),
                Some(
                    "github.com"
                        | "raw.githubusercontent.com"
                        | "objects.githubusercontent.com"
                        | "release-assets.githubusercontent.com"
                        | "github-releases.githubusercontent.com"
                        | "api.github.com"
                )
            );
            if u.scheme() == "https" && allowed && a.previous().len() < 8 {
                a.follow()
            } else {
                a.error("Untrusted redirect")
            }
        }))
        .build()?)
}
async fn api<T: serde::de::DeserializeOwned>(c: &Client, path: &str) -> Result<T> {
    let r = c
        .get(format!("https://api.github.com{path}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;
    if r.status() == StatusCode::FORBIDDEN || r.status() == StatusCode::TOO_MANY_REQUESTS {
        bail!("GitHub API rate limit or access restriction. Try again later.");
    }
    Ok(r.error_for_status()?.json().await?)
}
fn owned(r: &Repo) -> bool {
    !r.private
        && r.owner.login.eq_ignore_ascii_case(OWNER)
        && r.visibility.as_deref().unwrap_or("public") == "public"
        && valid_repo(&r.name)
}
fn screenshot_url(repo: &str, branch: &str, path: &str) -> Option<String> {
    if !valid_repo(repo)
        || !valid_repo(branch)
        || path.is_empty()
        || path.contains("..")
        || path.starts_with('/')
        || path.contains('\\')
    {
        return None;
    }
    let mut u = url::Url::parse("https://raw.githubusercontent.com/").ok()?;
    {
        let mut seg = u.path_segments_mut().ok()?;
        seg.push(OWNER).push(repo).push(branch);
        for p in path.split('/') {
            seg.push(p);
        }
    }
    Some(u.to_string())
}
pub fn asset_url_valid(repo: &str, tag: &str, a: &Asset) -> bool {
    if !valid_repo(repo)
        || tag.is_empty()
        || tag.contains(['/', '\\'])
        || !crate::security::valid_name(&a.name)
    {
        return false;
    }
    let Ok(u) = url::Url::parse(&a.url) else {
        return false;
    };
    let parts: Vec<_> = u.path_segments().map(|s| s.collect()).unwrap_or_default();
    let decode = |s: &str| percent_decode(s);
    u.scheme() == "https"
        && u.host_str() == Some("github.com")
        && u.port().is_none()
        && u.username().is_empty()
        && parts.len() == 6
        && parts[0].eq_ignore_ascii_case(OWNER)
        && parts[1].eq_ignore_ascii_case(repo)
        && parts[2] == "releases"
        && parts[3] == "download"
        && decode(parts[4]) == tag
        && decode(parts[5]) == a.name
}
fn percent_decode(s: &str) -> String {
    let mut bytes = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(h) = std::str::from_utf8(&b[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(h, 16) {
                    bytes.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        bytes.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
pub async fn inspect(c: &Client, mut p: Project, include_pre: bool) -> Result<Project> {
    if !valid_repo(&p.repo) {
        bail!("Invalid repository name");
    }
    let r: Repo = api(c, &format!("/repos/{OWNER}/{}", p.repo)).await?;
    if !owned(&r) {
        bail!("Repository is restricted or unverified");
    }
    p.visibility = "public".into();
    p.verified_at = Some(now());
    p.updated_at = r.updated_at;
    if p.desc.is_empty() {
        p.desc = r.description.unwrap_or_default();
    }
    if let Some(path) = p.screenshot.clone() {
        if !path.starts_with("https://raw.githubusercontent.com/") {
            p.screenshot = screenshot_url(&p.repo, &r.default_branch, &path);
        }
    }
    let releases: Vec<Release> = api(
        c,
        &format!("/repos/{OWNER}/{}/releases?per_page=20", p.repo),
    )
    .await?;
    let release = releases
        .into_iter()
        .find(|r| !r.draft && (include_pre || !r.prerelease));
    p.assets.clear();
    p.version.clear();
    p.release_tag.clear();
    p.release_url = None;
    p.notes.clear();
    p.pre = false;
    p.published_at = None;
    if let Some(r) = release {
        p.version = r.tag_name.trim_start_matches('v').into();
        p.release_tag = r.tag_name;
        p.pre = r.prerelease;
        p.release_url = Some(r.html_url);
        p.notes = r.body.unwrap_or_default();
        p.published_at = r.published_at;
        p.assets = r
            .assets
            .into_iter()
            .map(|a| Asset {
                id: a.id,
                name: a.name,
                url: a.browser_download_url,
                size: a.size,
                digest: a.digest,
            })
            .filter(|a| asset_url_valid(&p.repo, &p.release_tag, a))
            .collect();
    }
    Ok(p)
}
fn browsing_projects(source: Source) -> Result<Vec<Project>> {
    if source.schema != 1 {
        bail!("Unsupported catalog schema {}", source.schema);
    }
    let mut projects: Vec<Project> = Vec::new();
    for mut p in source.projects {
        if !valid_repo(&p.repo)
            || projects
                .iter()
                .any(|old| old.repo.eq_ignore_ascii_case(&p.repo))
        {
            continue;
        }
        if p.visibility == "public" {
            p.visibility = "cached public".into();
        } else {
            p.visibility = "restricted or unverified".into();
        }
        if let Some(path) = p.screenshot.take() {
            if p.visibility == "cached public" {
                p.screenshot = screenshot_url(
                    &p.repo,
                    p.branch.as_deref().unwrap_or("main"),
                    &path,
                );
            }
        }
        // Listing data is not a live release authorization.
        p.verified_at = None;
        p.release_url = None;
        p.assets.clear();
        projects.push(p);
    }
    if projects.is_empty() {
        bail!("Empty catalog");
    }
    Ok(projects)
}
pub fn bundled_projects() -> Result<Vec<Project>> {
    let source: Source = serde_json::from_str(
        include_str!("../../catalog-source.json").trim_start_matches('\u{feff}'),
    )?;
    browsing_projects(source)
}
pub async fn refresh(c: &Client, previous: Catalog, include_pre: bool) -> Result<Catalog> {
    let response = c.get(CATALOG).send().await?.error_for_status()?;
    let source: Source = response.json().await.context("Invalid catalog schema")?;
    let mut projects = browsing_projects(source)?;
    // Preserve already checked assets only when the published release still matches.
    // Manager::enqueue independently checks the actual public release again.
    for p in &mut projects {
        if p.visibility != "cached public" || (p.pre && !include_pre) {
            continue;
        }
        if let Some(old) = previous.projects.iter().find(|old| {
            old.repo.eq_ignore_ascii_case(&p.repo)
                && old.release_tag == p.release_tag
                && old.verified_at.is_some()
                && (!old.pre || include_pre)
        }) {
            p.assets = old.assets.clone();
            p.release_url = old.release_url.clone();
            p.verified_at = old.verified_at.clone();
            p.published_at = old.published_at.clone();
            p.updated_at = old.updated_at.clone();
        }
    }
    Ok(Catalog {
        projects,
        checked_at: Some(now()),
        warning: None,
    })
}
pub fn newer(latest: &str, installed: &str) -> bool {
    match (
        semver::Version::parse(latest.trim_start_matches('v')),
        semver::Version::parse(installed.trim_start_matches('v')),
    ) {
        (Ok(a), Ok(b)) => a > b,
        _ => false,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_listing_includes_new_projects_without_authorizing_downloads() {
        let projects = bundled_projects().unwrap();
        for repo in ["AppPilot", "DocForge"] {
            let p = projects.iter().find(|p| p.repo == repo).unwrap();
            let url = p.screenshot.as_deref().unwrap();
            assert!(url.starts_with("https://raw.githubusercontent.com/usernotfound444/"));
            assert!(p.assets.is_empty());
            assert!(p.verified_at.is_none());
        }
    }
    #[test]
    fn versions() {
        assert!(newer("v2.0.0", "1.9.9"));
        assert!(!newer("1.0.0-beta.1", "1.0.0"));
        assert!(!newer("unknown", "1.0.0"));
    }
    #[test]
    fn trusted_assets() {
        let mut a = Asset {
            name: "a.zip".into(),
            url: "https://github.com/usernotfound444/Test/releases/download/v1/a.zip".into(),
            ..Default::default()
        };
        assert!(asset_url_valid("Test", "v1", &a));
        a.url = "https://evil.test/usernotfound444/Test/releases/download/v1/a.zip".into();
        assert!(!asset_url_valid("Test", "v1", &a));
    }
    #[test]
    fn repo_names() {
        assert!(!valid_repo("../x"));
        assert!(valid_repo("FileSense"));
    }
    #[test]
    fn bundled_schema() {
        let s: Source = serde_json::from_str(
            include_str!("../../catalog-source.json").trim_start_matches('\u{feff}'),
        )
        .unwrap();
        assert!(s.projects.iter().any(|p| p.repo == "EndlessDescent"));
    }
}
