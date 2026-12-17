//! Reusable config-driven Guya / Cubari JSON API template engine.
//!
//! Provenance: API routes (`/api/get_all_series`, `/api/series/<slug>`, and
//! `/media/manga/<slug>/chapters/<folder>/<group>/<page>`) follow HaruNeko's
//! `Guya` decorator at pinned revision `835ca75c378c1ffb7230f098c2b65199e51c105b`
//! (see `docs/HARUNEKO.md`). Pure Rust JSON parsing with strict HTTPS/host
//! validation and anti-bot interstitial checks.

use crate::{
    chapters::RemoteChapter,
    connector::validate_site_response_for,
    provider::Source,
    search::{SearchHit, SearchMode},
};
use anyhow::{ensure, Context, Result};
use reqwest::{header, Client, RequestBuilder, Url};
use serde::{de::DeserializeOwned, Deserialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    future::Future,
    marker::PhantomData,
};

const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

/// Configuration describing a single Guya-compatible site.
#[derive(Clone, Copy, Debug)]
pub struct SiteConfig {
    pub name: &'static str,
    pub host: &'static str,
}

pub trait GuyaSite {
    const CONFIG: SiteConfig;
}

/// Generic `Source` adapter for any configured Guya site.
pub struct Guya<S: GuyaSite>(PhantomData<S>);

impl<S: GuyaSite> Source for Guya<S> {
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
        let url = Url::parse(&format!("https://{}/api/get_all_series", config.host))?;
        let catalog: BTreeMap<String, CatalogSeries> =
            fetch_json(client, url, &home, config).await?;
        let homepage_query = query.trim_end_matches('/') == home.trim_end_matches('/');
        search_hits(catalog, config, query, homepage_query, limit)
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
        let endpoint = Url::parse(&format!("https://{}/api/series/{id}", config.host))?;
        let request = client.get(endpoint).header(header::REFERER, url.as_str());
        let body = read_html(request).await?;
        validate_site_response_for(config.name, &body)?;
        let series: SeriesResponse = serde_json::from_str(&body)
            .with_context(|| format!("invalid {} series JSON", config.name))?;
        chapter_entries(id, series, config)
    }

    async fn pages<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        id: &str,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>> {
        let config = &S::CONFIG;
        let (series_slug, chapter_key) = chapter_parts_for(config, url)
            .with_context(|| format!("invalid {} chapter URL", config.name))?;
        ensure!(
            chapter_key == id,
            "{} chapter URL and ID disagree",
            config.name
        );
        let endpoint = Url::parse(&format!("https://{}/api/series/{series_slug}", config.host))?;
        let request = client.get(endpoint).header(header::REFERER, url.as_str());
        let body = read_html(request).await?;
        validate_site_response_for(config.name, &body)?;
        let series: SeriesResponse = serde_json::from_str(&body)
            .with_context(|| format!("invalid {} chapter JSON", config.name))?;
        page_urls(series_slug, &chapter_key, series, config)
    }
}

pub struct DankeFursLesenSite;
impl GuyaSite for DankeFursLesenSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "DankeFursLesen",
        host: "danke.moe",
    };
}
pub type DankeFursLesen = Guya<DankeFursLesenSite>;

pub struct HachirumiSite;
impl GuyaSite for HachirumiSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "Hachirumi",
        host: "hachirumi.com",
    };
}
pub type Hachirumi = Guya<HachirumiSite>;

#[derive(Deserialize)]
struct CatalogSeries {
    slug: String,
    #[serde(default)]
    cover: Option<String>,
}

#[derive(Deserialize)]
struct SeriesResponse {
    #[serde(default)]
    preferred_sort: Vec<String>,
    #[serde(default)]
    chapters: HashMap<String, ChapterEntry>,
}

#[derive(Deserialize)]
struct ChapterEntry {
    #[serde(default)]
    title: String,
    folder: String,
    #[serde(default)]
    groups: HashMap<String, Vec<String>>,
    #[serde(default)]
    release_date: HashMap<String, i64>,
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
    let rest = url.path().strip_prefix("/read/manga/")?;
    let slug = rest.strip_suffix('/').unwrap_or(rest);
    valid_segment(slug).then(|| slug.to_owned())
}

pub fn chapter_parts_for<'a>(config: &SiteConfig, url: &'a Url) -> Option<(&'a str, String)> {
    if !is_site_origin(config, url) {
        return None;
    }
    let rest = url.path().strip_prefix("/read/manga/")?;
    let trimmed = rest.strip_suffix('/').unwrap_or(rest);
    let segments: Vec<_> = trimmed.split('/').collect();
    if !(2..=3).contains(&segments.len()) {
        return None;
    }
    let series = segments[0];
    let chapter = segments[1];
    if !valid_segment(series) || !valid_segment(chapter) {
        return None;
    }
    Some((series, chapter.to_owned()))
}

pub fn chapter_id_for(config: &SiteConfig, url: &Url) -> Option<String> {
    Some(chapter_parts_for(config, url)?.1)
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
    catalog: BTreeMap<String, CatalogSeries>,
    config: &SiteConfig,
    query: &str,
    homepage_query: bool,
    limit: usize,
) -> Result<Vec<SearchHit>> {
    let base = Url::parse(&site_home(config))?;
    let query_lower = query.to_ascii_lowercase();
    let mut seen = HashSet::new();
    let mut hits = Vec::new();

    for (raw_title, entry) in catalog {
        let title = raw_title.trim();
        if title.is_empty() || !valid_segment(&entry.slug) || !seen.insert(entry.slug.clone()) {
            continue;
        }
        if !homepage_query && !title.to_ascii_lowercase().contains(&query_lower) {
            continue;
        }
        let url = Url::parse(&format!(
            "https://{}/read/manga/{}/",
            config.host, entry.slug
        ))?;
        let cover = entry.cover.as_deref().and_then(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return None;
            }
            let parsed = base.join(trimmed).ok()?;
            (is_site_origin(config, &parsed) && parsed.path().starts_with("/media/"))
                .then_some(parsed)
        });
        hits.push(SearchHit::from_urls(title.to_owned(), url, cover));
        if hits.len() >= limit {
            break;
        }
    }
    Ok(hits)
}

fn pick_group<'a>(
    preferred_sort: &'a [String],
    groups: &'a HashMap<String, Vec<String>>,
) -> Option<&'a str> {
    for group in preferred_sort {
        if groups.get(group).is_some_and(|pages| !pages.is_empty()) {
            return Some(group.as_str());
        }
    }
    let mut keys: Vec<_> = groups
        .iter()
        .filter(|(_, pages)| !pages.is_empty())
        .map(|(k, _)| k.as_str())
        .collect();
    keys.sort_unstable();
    keys.into_iter().next()
}

fn chapter_entries(
    series_slug: &str,
    series: SeriesResponse,
    config: &SiteConfig,
) -> Result<Vec<RemoteChapter>> {
    ensure!(
        valid_segment(series_slug),
        "invalid {} series slug",
        config.name
    );
    let mut entries: Vec<(String, ChapterEntry)> = series
        .chapters
        .into_iter()
        .filter(|(num, ch)| {
            valid_segment(num) && pick_group(&series.preferred_sort, &ch.groups).is_some()
        })
        .collect();
    entries.sort_by(
        |(a, _), (b, _)| match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(left), Ok(right)) => right.total_cmp(&left).then_with(|| b.cmp(a)),
            _ => b.cmp(a),
        },
    );

    entries
        .into_iter()
        .map(|(num, chapter)| {
            let url = Url::parse(&format!(
                "https://{}/read/manga/{series_slug}/{num}/",
                config.host
            ))?;
            let extra = chapter.title.trim();
            let title = if extra.is_empty() {
                format!("Chapter {num}")
            } else {
                format!("Chapter {num} - {extra}")
            };
            let group = pick_group(&series.preferred_sort, &chapter.groups);
            let published_at = group
                .and_then(|g| chapter.release_date.get(g).copied())
                .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
                .map(|date| date.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true));
            Ok(RemoteChapter {
                id: num,
                title,
                url,
                published_at,
                mangadex: None,
            })
        })
        .collect()
}

fn page_urls(
    series_slug: &str,
    chapter_key: &str,
    series: SeriesResponse,
    config: &SiteConfig,
) -> Result<Vec<Url>> {
    ensure!(
        valid_segment(series_slug) && valid_segment(chapter_key),
        "invalid {} chapter reference",
        config.name
    );
    let chapter = series
        .chapters
        .get(chapter_key)
        .with_context(|| format!("{} chapter {chapter_key} not found", config.name))?;
    ensure!(
        valid_segment(&chapter.folder),
        "invalid {} chapter folder",
        config.name
    );
    let group = pick_group(&series.preferred_sort, &chapter.groups)
        .with_context(|| format!("{} chapter {chapter_key} has no pages", config.name))?;
    ensure!(valid_segment(group), "invalid {} group ID", config.name);

    let expected_prefix = format!(
        "/media/manga/{series_slug}/chapters/{}/{group}/",
        chapter.folder
    );
    let mut seen = HashSet::new();
    let mut urls = Vec::new();
    for raw_page in &chapter.groups[group] {
        let trimmed = raw_page.trim();
        let (file_part, query_part) = match trimmed.split_once('?') {
            Some((file, query)) => (file, Some(query)),
            None => (trimmed, None),
        };
        if !valid_segment(file_part) {
            continue;
        }
        let mut url = Url::parse(&format!(
            "https://{}{expected_prefix}{file_part}",
            config.host
        ))?;
        if let Some(query) = query_part {
            if !query.chars().any(char::is_control) && !query.contains('#') {
                url.set_query(Some(query));
            }
        }
        if is_site_origin(config, &url)
            && url.path().starts_with(&expected_prefix)
            && seen.insert(url.clone())
        {
            urls.push(url);
        }
    }
    ensure!(
        !urls.is_empty(),
        "no valid {} pages found for chapter {chapter_key}",
        config.name
    );
    Ok(urls)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_CONFIG: SiteConfig = SiteConfig {
        name: "TestGuya",
        host: "guya.example",
    };

    #[test]
    fn guya_maps_catalog_chapters_and_pages_and_blocks_unsafe_paths() -> Result<()> {
        let catalog: BTreeMap<String, CatalogSeries> =
            serde_json::from_str(include_str!("../fixtures/guya/all_series.json"))?;
        let hits = search_hits(catalog, &TEST_CONFIG, "clockwork", false, 10)?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Clockwork Atelier");
        assert_eq!(
            hits[0].url,
            "https://guya.example/read/manga/clockwork-atelier/"
        );
        assert_eq!(
            hits[0].cover_url.as_deref(),
            Some("https://guya.example/media/manga/clockwork-atelier/volume_covers/1/cover.png")
        );

        let all_catalog: BTreeMap<String, CatalogSeries> =
            serde_json::from_str(include_str!("../fixtures/guya/all_series.json"))?;
        let home_hits = search_hits(all_catalog, &TEST_CONFIG, "https://guya.example/", true, 10)?;
        assert_eq!(home_hits.len(), 2);
        assert!(home_hits[1].cover_url.is_none());

        let series: SeriesResponse =
            serde_json::from_str(include_str!("../fixtures/guya/series.json"))?;
        let chapters = chapter_entries("clockwork-atelier", series, &TEST_CONFIG)?;
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].id, "10.5");
        assert_eq!(chapters[0].title, "Chapter 10.5");
        assert_eq!(chapters[1].id, "2");
        assert_eq!(chapters[1].title, "Chapter 2 - Second Bell");
        assert_eq!(
            chapters[1].published_at.as_deref(),
            Some("2026-01-01T00:00:00Z")
        );

        let series_for_pages: SeriesResponse =
            serde_json::from_str(include_str!("../fixtures/guya/series.json"))?;
        let pages = page_urls("clockwork-atelier", "2", series_for_pages, &TEST_CONFIG)?;
        assert_eq!(
            pages.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://guya.example/media/manga/clockwork-atelier/chapters/0002_abc123/2/10.png?v2",
                "https://guya.example/media/manga/clockwork-atelier/chapters/0002_abc123/2/02.png",
            ]
        );
        Ok(())
    }

    #[test]
    fn guya_validates_routes_strictly() -> Result<()> {
        assert_eq!(
            DankeFursLesen::series_id(&Url::parse("https://danke.moe/read/manga/sample-slug/")?)
                .as_deref(),
            Some("sample-slug")
        );
        assert_eq!(
            Hachirumi::chapter_id(&Url::parse(
                "https://hachirumi.com/read/manga/sample-slug/10.5/"
            )?)
            .as_deref(),
            Some("10.5")
        );
        assert!(
            Hachirumi::series_id(&Url::parse("http://hachirumi.com/read/manga/sample-slug/")?)
                .is_none()
        );
        assert!(DankeFursLesen::chapter_id(&Url::parse(
            "https://danke.moe.example/read/manga/sample-slug/1/"
        )?)
        .is_none());
        Ok(())
    }
}
