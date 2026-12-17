//! Reusable config-driven PizzaReader JSON API template engine.
//!
//! Provenance: REST endpoints (`/api/comics`, `/api/comics/<slug>`, and
//! `/api/read/...`) follow HaruNeko's `PizzaReader` decorator at pinned
//! revision `835ca75c378c1ffb7230f098c2b65199e51c105b` (see `docs/HARUNEKO.md`).
//! Pure Rust JSON parsing with strict HTTPS/host validation and anti-bot checks.

use crate::{
    chapters::RemoteChapter,
    connector::validate_site_response_for,
    provider::Source,
    search::{SearchHit, SearchMode},
};
use anyhow::{ensure, Context, Result};
use reqwest::{header, Client, RequestBuilder, Url};
use serde::{de::DeserializeOwned, Deserialize};
use std::{collections::HashSet, future::Future, marker::PhantomData};

const MAX_JSON_BYTES: usize = 8 * 1024 * 1024;

/// Configuration describing a single PizzaReader site.
#[derive(Clone, Copy, Debug)]
pub struct SiteConfig {
    pub name: &'static str,
    pub host: &'static str,
    /// Extra HTTPS image hosts allowed in addition to `host`.
    pub image_hosts: &'static [&'static str],
}

pub trait PizzaReaderSite {
    const CONFIG: SiteConfig;
}

/// Generic `Source` adapter for any configured PizzaReader site.
pub struct PizzaReader<S: PizzaReaderSite>(PhantomData<S>);

impl<S: PizzaReaderSite> Source for PizzaReader<S> {
    fn series_id(url: &Url) -> Option<String> {
        series_id_for(&S::CONFIG, url)
    }

    fn chapter_id(url: &Url) -> Option<String> {
        chapter_id_for(&S::CONFIG, url)
    }

    async fn search(
        client: &Client,
        query: &str,
        limit: usize,
        _mode: SearchMode,
    ) -> Result<Vec<SearchHit>> {
        let config = &S::CONFIG;
        let query = query.trim();
        ensure!(!query.is_empty(), "{} search query is empty", config.name);
        ensure!(
            query.len() <= 200,
            "{} search query is too long",
            config.name
        );
        if limit == 0 {
            return Ok(Vec::new());
        }
        let home = site_home(config);
        let url = Url::parse(&format!("https://{}/api/comics", config.host))?;
        let response: ComicsResponse = fetch_json(client, url, &home, config).await?;
        let homepage_query = query.trim_end_matches('/') == home.trim_end_matches('/');
        search_hits(response, config, query, homepage_query, limit)
    }

    async fn chapters<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        id: &str,
        _language: Option<&str>,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<RemoteChapter>> {
        let config = &S::CONFIG;
        ensure!(
            series_id_for(config, url).as_deref() == Some(id),
            "invalid {} series URL",
            config.name
        );
        let endpoint = Url::parse(&format!("https://{}/api/comics/{id}", config.host))?;
        let request = client.get(endpoint).header(header::REFERER, url.as_str());
        let body = read_html(request).await?;
        validate_site_response_for(config.name, &body)?;
        let response: SingleComicResponse = serde_json::from_str(&body)
            .with_context(|| format!("invalid {} comic JSON", config.name))?;
        chapter_entries(id, response, config)
    }

    async fn pages<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        id: &str,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>> {
        let config = &S::CONFIG;
        let chapter_path = chapter_id_for(config, url)
            .with_context(|| format!("invalid {} chapter URL", config.name))?;
        ensure!(
            chapter_path == id,
            "{} chapter URL and ID disagree",
            config.name
        );
        let endpoint = Url::parse(&format!("https://{}/api{chapter_path}", config.host))?;
        let request = client.get(endpoint).header(header::REFERER, url.as_str());
        let body = read_html(request).await?;
        validate_site_response_for(config.name, &body)?;
        let response: ChapterPagesResponse = serde_json::from_str(&body)
            .with_context(|| format!("invalid {} chapter pages JSON", config.name))?;
        page_urls(response, url, config)
    }
}

pub struct HniScanTradSite;
impl PizzaReaderSite for HniScanTradSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "HniScanTrad",
        host: "hni-scantrad.net",
        image_hosts: &[],
    };
}
pub type HniScanTrad = PizzaReader<HniScanTradSite>;

pub struct FMTeamSite;
impl PizzaReaderSite for FMTeamSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "FMTeam",
        host: "fmteam.fr",
        image_hosts: &[],
    };
}
pub type FMTeam = PizzaReader<FMTeamSite>;

pub struct LupiTeamSite;
impl PizzaReaderSite for LupiTeamSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "LupiTeam",
        host: "lupiteam.net",
        image_hosts: &[],
    };
}
pub type LupiTeam = PizzaReader<LupiTeamSite>;

#[derive(Deserialize)]
struct ComicsResponse {
    #[serde(default)]
    comics: Vec<ComicEntry>,
}

#[derive(Deserialize)]
struct ComicEntry {
    title: String,
    slug: String,
    #[serde(default)]
    thumbnail: Option<String>,
    #[serde(default, deserialize_with = "deserialize_bool_or_int")]
    hidden: bool,
}

#[derive(Deserialize)]
struct SingleComicResponse {
    comic: ComicDetail,
}

#[derive(Deserialize)]
struct ComicDetail {
    #[serde(default)]
    chapters: Vec<ChapterEntry>,
}

#[derive(Deserialize)]
struct ChapterEntry {
    #[serde(default)]
    full_title: String,
    #[serde(default)]
    title: String,
    url: String,
    #[serde(default)]
    published_on: Option<String>,
    #[serde(default, deserialize_with = "deserialize_bool_or_int")]
    hidden: bool,
    #[serde(default, deserialize_with = "deserialize_bool_or_int")]
    licensed: bool,
}

fn deserialize_bool_or_int<'de, D>(deserializer: D) -> std::result::Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum BoolOrInt {
        Bool(bool),
        Int(i64),
        Null,
    }
    Ok(match Option::<BoolOrInt>::deserialize(deserializer)? {
        Some(BoolOrInt::Bool(value)) => value,
        Some(BoolOrInt::Int(value)) => value != 0,
        Some(BoolOrInt::Null) | None => false,
    })
}

#[derive(Deserialize)]
struct ChapterPagesResponse {
    chapter: ChapterPages,
}

#[derive(Deserialize)]
struct ChapterPages {
    #[serde(default)]
    pages: Vec<String>,
}

fn site_home(config: &SiteConfig) -> String {
    format!("https://{}/", config.host)
}

fn is_site_origin(config: &SiteConfig, url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(config.host)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= 160
        && segment != "."
        && segment != ".."
        && !segment.contains(['/', '\\', '?', '#', '%'])
        && !segment.chars().any(char::is_control)
}

pub fn series_id_for(config: &SiteConfig, url: &Url) -> Option<String> {
    if !is_site_origin(config, url) {
        return None;
    }
    let rest = url.path().strip_prefix("/comics/")?;
    let slug = rest.strip_suffix('/').unwrap_or(rest);
    valid_segment(slug).then(|| slug.to_owned())
}

pub fn chapter_id_for(config: &SiteConfig, url: &Url) -> Option<String> {
    if !is_site_origin(config, url) {
        return None;
    }
    let rest = url.path().strip_prefix("/read/")?;
    let trimmed = rest.strip_suffix('/').unwrap_or(rest);
    let segments: Vec<_> = trimmed.split('/').collect();
    if segments.len() < 2 || segments.len() > 10 || segments.iter().any(|s| !valid_segment(s)) {
        return None;
    }
    Some(format!("/read/{trimmed}"))
}

async fn fetch_json<T: DeserializeOwned>(
    client: &Client,
    url: Url,
    referer: &str,
    config: &SiteConfig,
) -> Result<T> {
    ensure!(
        is_site_origin(config, &url),
        "invalid {} API URL",
        config.name
    );
    let mut response = client
        .get(url)
        .header(header::REFERER, referer)
        .send()
        .await
        .map_err(reqwest::Error::without_url)
        .with_context(|| format!("request {} API", config.name))?;
    let final_url = response.url().clone();
    ensure!(
        is_site_origin(config, &final_url),
        "unexpected {} API redirect",
        config.name
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len().saturating_add(chunk.len()) <= MAX_JSON_BYTES,
            "{} API response is too large",
            config.name
        );
        bytes.extend_from_slice(&chunk);
    }
    if let Ok(text) = std::str::from_utf8(&bytes) {
        validate_site_response_for(config.name, text)?;
    }
    ensure!(
        response.status().is_success(),
        "{} API returned HTTP {}",
        config.name,
        response.status()
    );
    serde_json::from_slice(&bytes).with_context(|| format!("invalid {} API JSON", config.name))
}

fn search_hits(
    response: ComicsResponse,
    config: &SiteConfig,
    query: &str,
    homepage_query: bool,
    limit: usize,
) -> Result<Vec<SearchHit>> {
    let base = Url::parse(&site_home(config))?;
    let query_lower = query.to_ascii_lowercase();
    let mut seen = HashSet::new();
    let mut hits = Vec::new();

    for comic in response.comics {
        let title = comic.title.trim();
        if comic.hidden
            || title.is_empty()
            || !valid_segment(&comic.slug)
            || !seen.insert(comic.slug.clone())
        {
            continue;
        }
        if !homepage_query && !title.to_ascii_lowercase().contains(&query_lower) {
            continue;
        }
        let url = Url::parse(&format!("https://{}/comics/{}", config.host, comic.slug))?;
        let cover = comic
            .thumbnail
            .as_deref()
            .and_then(|raw| allowed_asset_url(&base, raw, config));
        hits.push(SearchHit::from_urls(title.to_owned(), url, cover));
        if hits.len() >= limit {
            break;
        }
    }
    Ok(hits)
}

fn chapter_entries(
    series_slug: &str,
    response: SingleComicResponse,
    config: &SiteConfig,
) -> Result<Vec<RemoteChapter>> {
    ensure!(
        valid_segment(series_slug),
        "invalid {} series slug",
        config.name
    );
    let base = Url::parse(&site_home(config))?;
    let expected_prefix = format!("/read/{series_slug}/");
    let mut seen = HashSet::new();
    let mut chapters = Vec::new();

    for entry in response.comic.chapters {
        if entry.hidden || entry.licensed {
            continue;
        }
        let Ok(mut url) = base.join(entry.url.trim()) else {
            continue;
        };
        url.set_query(None);
        url.set_fragment(None);
        let Some(chapter_id) = chapter_id_for(config, &url) else {
            continue;
        };
        if !chapter_id.starts_with(&expected_prefix) || !seen.insert(chapter_id.clone()) {
            continue;
        }
        let title = entry.full_title.trim();
        let title = if title.is_empty() {
            entry.title.trim()
        } else {
            title
        };
        if title.is_empty() {
            continue;
        }
        let published_at = entry
            .published_on
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        chapters.push(RemoteChapter {
            id: chapter_id,
            title: title.to_owned(),
            url,
            published_at,
            mangadex: None,
        });
    }
    Ok(chapters)
}

fn page_urls(response: ChapterPagesResponse, base: &Url, config: &SiteConfig) -> Result<Vec<Url>> {
    let mut seen = HashSet::new();
    let mut urls = Vec::new();
    for raw in response.chapter.pages {
        if let Some(url) = allowed_asset_url(base, &raw, config) {
            if seen.insert(url.clone()) {
                urls.push(url);
            }
        }
    }
    ensure!(!urls.is_empty(), "no valid {} pages found", config.name);
    Ok(urls)
}

fn allowed_asset_url(base: &Url, raw: &str, config: &SiteConfig) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") {
        return None;
    }
    let mut url = base.join(trimmed).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    url.set_fragment(None);
    let host = url.host_str()?;
    let allowed =
        url.origin() == base.origin() || host == config.host || config.image_hosts.contains(&host);
    allowed.then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_CONFIG: SiteConfig = SiteConfig {
        name: "TestPizza",
        host: "pizza.example",
        image_hosts: &[],
    };

    #[test]
    fn pizzareader_maps_catalog_chapters_and_pages_strictly() -> Result<()> {
        let comics: ComicsResponse =
            serde_json::from_str(include_str!("../fixtures/pizzareader/comics.json"))?;
        let hits = search_hits(comics, &TEST_CONFIG, "harbor", false, 10)?;
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Harbor Boxing");
        assert_eq!(hits[0].url, "https://pizza.example/comics/harbor-boxing");
        assert_eq!(
            hits[0].cover_url.as_deref(),
            Some("https://pizza.example/storage/comics/harbor/cover.jpg?v=1")
        );
        assert_eq!(hits[1].title, "Midnight Harbor");
        assert!(hits[1].cover_url.is_none());

        let detail: SingleComicResponse =
            serde_json::from_str(include_str!("../fixtures/pizzareader/comic.json"))?;
        let chapters = chapter_entries("harbor-boxing", detail, &TEST_CONFIG)?;
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].id, "/read/harbor-boxing/en/vol/13/ch/134");
        assert_eq!(chapters[0].title, "Vol. 13 - Chapter 134: Champion");
        assert_eq!(
            chapters[0].published_at.as_deref(),
            Some("2025-06-24T13:05:00.000000Z")
        );
        assert_eq!(chapters[1].id, "/read/harbor-boxing/en/vol/13/ch/133");

        let chapter_pages: ChapterPagesResponse =
            serde_json::from_str(include_str!("../fixtures/pizzareader/chapter.json"))?;
        let pages = page_urls(chapter_pages, &chapters[0].url, &TEST_CONFIG)?;
        assert_eq!(
            pages.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://pizza.example/storage/comics/harbor/00.jpg?v=1",
                "https://pizza.example/storage/comics/harbor/01.jpg?v=1",
            ]
        );
        Ok(())
    }

    #[test]
    fn pizzareader_validates_routes_strictly() -> Result<()> {
        assert_eq!(
            HniScanTrad::series_id(&Url::parse("https://hni-scantrad.net/comics/buyuden")?)
                .as_deref(),
            Some("buyuden")
        );
        assert_eq!(
            FMTeam::chapter_id(&Url::parse("https://fmteam.fr/read/batuque/fr/vol/1/ch/1")?)
                .as_deref(),
            Some("/read/batuque/fr/vol/1/ch/1")
        );
        assert!(LupiTeam::series_id(&Url::parse("http://lupiteam.net/comics/area")?).is_none());
        assert!(FMTeam::chapter_id(&Url::parse(
            "https://fmteam.fr.example/read/batuque/fr/vol/1/ch/1"
        )?)
        .is_none());
        Ok(())
    }
}
