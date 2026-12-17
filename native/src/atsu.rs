//! Public Atsu catalog, chapter and reader APIs.
use crate::{
    chapters::RemoteChapter,
    provider::Source,
    search::{SearchHit, SearchMode},
};
use anyhow::{ensure, Context, Result};
use reqwest::{header, Client, RequestBuilder, Url};
use serde::{de::DeserializeOwned, Deserialize};
use std::{
    collections::{HashMap, HashSet},
    future::Future,
};

const SITE: &str = "https://atsu.moe";
const CDN: &str = "https://cdn.atsu.moe";
const MAX_RESULTS: usize = 100;
const MAX_JSON_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const USER_AGENT: &str = concat!("RustyNeko/", env!("CARGO_PKG_VERSION"));

pub struct Atsu;

impl Source for Atsu {
    fn series_id(url: &Url) -> Option<String> {
        let mut parts = site_path(url)?;
        if parts.next()? != "manga" {
            return None;
        }
        let id = parts.next()?;
        (parts.next().is_none() && is_id(id)).then(|| id.to_owned())
    }

    fn chapter_id(url: &Url) -> Option<String> {
        let (_, chapter_id) = reader_ids(url)?;
        Some(chapter_id.to_owned())
    }

    async fn search(
        client: &Client,
        query: &str,
        limit: usize,
        _mode: SearchMode,
    ) -> Result<Vec<SearchHit>> {
        let query = query.trim();
        ensure!(!query.is_empty(), "Atsu search query is empty");
        ensure!(query.len() <= 200, "Atsu search query is too long");
        let limit = limit.min(MAX_RESULTS);
        let endpoint = api_url(
            "/collections/manga/documents/search",
            &[
                ("q", query),
                ("query_by", "title"),
                ("page", "1"),
                ("per_page", &limit.to_string()),
            ],
        )?;
        let response = fetch_json(client, endpoint, SITE).await?;
        search_hits(response, limit)
    }

    async fn chapters<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        id: &str,
        _language: Option<&str>,
        _read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<RemoteChapter>> {
        let endpoint = api_url("/api/manga/allChapters", &[("mangaId", id)])?;
        let response = fetch_json(client, endpoint, url.as_str()).await?;
        chapter_entries(id, response)
    }

    async fn pages<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        id: &str,
        _read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>> {
        let (series_id, chapter_id) = reader_ids(url).context("invalid Atsu reader URL")?;
        ensure!(chapter_id == id, "Atsu reader URL and chapter ID disagree");
        let endpoint = api_url(
            "/api/read/chapter",
            &[("mangaId", series_id), ("chapterId", chapter_id)],
        )?;
        let response = fetch_json(client, endpoint, url.as_str()).await?;
        page_urls(chapter_id, response)
    }
}

fn site_path(url: &Url) -> Option<impl Iterator<Item = &str>> {
    if url.scheme() != "https"
        || url.host_str() != Some("atsu.moe")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let path = url.path().strip_prefix('/')?;
    Some(path.strip_suffix('/').unwrap_or(path).split('/'))
}

fn reader_ids(url: &Url) -> Option<(&str, &str)> {
    let mut parts = site_path(url)?;
    if parts.next()? != "read" {
        return None;
    }
    let manga = parts.next()?;
    let chapter = parts.next()?;
    (parts.next().is_none() && is_id(manga) && is_id(chapter)).then_some((manga, chapter))
}

fn api_url(path: &str, query: &[(&str, &str)]) -> Result<Url> {
    Ok(Url::parse_with_params(&format!("{SITE}{path}"), query)?)
}

async fn fetch_json<T: DeserializeOwned>(client: &Client, url: Url, referer: &str) -> Result<T> {
    let mut response = client
        .get(url.clone())
        .header(header::USER_AGENT, USER_AGENT)
        .header(header::REFERER, referer)
        .send()
        .await
        .map_err(reqwest::Error::without_url)?;
    ensure!(response.url() == &url, "unexpected Atsu API redirect");
    let status = response.status();
    ensure!(status.is_success(), "Atsu API returned HTTP {status}");
    ensure!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|content_type| content_type.split(';').next() == Some("application/json")),
        "Atsu API returned a non-JSON response"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len().saturating_add(chunk.len()) <= MAX_JSON_BYTES,
            "Atsu API response is too large"
        );
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).context("invalid Atsu API response")
}

#[derive(Deserialize)]
struct SearchResponse {
    hits: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    document: Manga,
}

#[derive(Deserialize)]
struct Manga {
    id: String,
    title: String,
    #[serde(rename = "type")]
    kind: String,
    poster: Option<String>,
}

#[derive(Deserialize)]
struct ChapterResponse {
    chapters: Vec<Chapter>,
}

#[derive(Deserialize)]
struct Chapter {
    id: String,
    title: String,
    number: f64,
    #[serde(rename = "createdAt")]
    created_at: Option<i64>,
}

#[derive(Deserialize)]
struct ReaderResponse {
    #[serde(rename = "readChapter")]
    chapter: ReaderChapter,
}

#[derive(Deserialize)]
struct ReaderChapter {
    id: String,
    #[serde(rename = "scanlationMangaId")]
    group_id: String,
    pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Page {
    image: String,
}

fn search_hits(response: SearchResponse, limit: usize) -> Result<Vec<SearchHit>> {
    let mut seen = HashSet::new();
    response
        .hits
        .into_iter()
        .map(|hit| hit.document)
        .filter(|manga| {
            matches!(manga.kind.as_str(), "Manga" | "Manhwa" | "Manhua")
                && is_id(&manga.id)
                && !manga.title.trim().is_empty()
                && seen.insert(manga.id.clone())
        })
        .take(limit)
        .map(|manga| {
            let cover = manga
                .poster
                .as_deref()
                .and_then(|path| cdn_asset(path, "/static/posters/"));
            let url = Url::parse(&format!("{SITE}/manga/{}", manga.id))?;
            Ok(SearchHit::from_urls(
                manga.title.trim().to_owned(),
                url,
                cover,
            ))
        })
        .collect()
}

fn chapter_entries(series_id: &str, mut response: ChapterResponse) -> Result<Vec<RemoteChapter>> {
    ensure!(is_id(series_id), "invalid Atsu series ID");
    let mut seen = HashSet::new();
    response
        .chapters
        .retain(|chapter| seen.insert(chapter.id.clone()));
    response
        .chapters
        .sort_by(|a, b| b.number.total_cmp(&a.number));
    let mut counts = HashMap::new();
    let titles: Vec<_> = response.chapters.iter().map(chapter_title).collect();
    for title in &titles {
        *counts.entry(title.as_str()).or_insert(0usize) += 1;
    }
    response
        .chapters
        .into_iter()
        .zip(&titles)
        .map(|(chapter, title)| {
            ensure!(is_id(&chapter.id), "invalid Atsu chapter ID");
            let url = Url::parse(&format!("{SITE}/read/{series_id}/{}", chapter.id))?;
            let title = if counts[title.as_str()] > 1 {
                format!("{title} [{}]", chapter.id)
            } else {
                title.clone()
            };
            Ok(RemoteChapter {
                id: chapter.id,
                title,
                url,
                published_at: chapter
                    .created_at
                    .and_then(chrono::DateTime::from_timestamp_millis)
                    .map(|date| date.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)),
                mangadex: None,
            })
        })
        .collect()
}

fn chapter_title(chapter: &Chapter) -> String {
    let title = chapter.title.trim();
    if title.is_empty() {
        format!("Chapter {}", chapter.number)
    } else {
        title.to_owned()
    }
}

fn page_urls(chapter_id: &str, response: ReaderResponse) -> Result<Vec<Url>> {
    let chapter = response.chapter;
    ensure!(
        is_id(chapter_id) && chapter.id == chapter_id,
        "wrong Atsu chapter"
    );
    ensure!(is_id(&chapter.group_id), "invalid Atsu scanlation ID");
    ensure!(!chapter.pages.is_empty(), "Atsu reader has no pages");

    let prefix = format!("/static/pages/{}/{chapter_id}/", chapter.group_id);
    chapter
        .pages
        .iter()
        .map(|page| cdn_asset(&page.image, &prefix).context("invalid Atsu page path"))
        .collect()
}

fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn cdn_asset(path: &str, prefix: &str) -> Option<Url> {
    let (name, extension) = path.strip_prefix(prefix)?.rsplit_once('.')?;
    if !is_id(name) || !is_id(extension) {
        return None;
    }
    Url::parse(&format!("{CDN}{path}")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atsu_maps_catalog_chapters_and_manifest_to_native_types() -> Result<()> {
        let hits = search_hits(
            serde_json::from_str(include_str!("../fixtures/atsu/search.json"))?,
            10,
        )?;
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Cobalt Workshop");
        assert_eq!(hits[0].url, "https://atsu.moe/manga/S_42");
        assert_eq!(
            hits[0].cover_url.as_deref(),
            Some("https://cdn.atsu.moe/static/posters/cobalt.avif")
        );
        assert!(hits[1].cover_url.is_none());

        let releases = chapter_entries(
            "S_42",
            serde_json::from_str(include_str!("../fixtures/atsu/chapters.json"))?,
        )?;
        assert_eq!(
            releases
                .iter()
                .map(|chapter| chapter.id.as_str())
                .collect::<Vec<_>>(),
            ["ch_2-alt", "ch_2", "ch_1"]
        );
        assert_eq!(releases[0].title, "Chapter 2 [ch_2-alt]");
        assert_eq!(releases[1].title, "Chapter 2 [ch_2]");
        assert_eq!(releases[1].url.as_str(), "https://atsu.moe/read/S_42/ch_2");
        assert_eq!(
            releases[2].published_at.as_deref(),
            Some("2026-01-01T00:00:00Z")
        );

        let pages = page_urls(
            &releases[1].id,
            serde_json::from_str(include_str!("../fixtures/atsu/reader.json"))?,
        )?;
        assert_eq!(
            pages.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://cdn.atsu.moe/static/pages/group1/ch_2/10.avif",
                "https://cdn.atsu.moe/static/pages/group1/ch_2/2.avif",
            ]
        );
        Ok(())
    }

    #[test]
    fn atsu_rejects_mismatched_chapters_and_unsafe_page_paths() {
        let reader = include_str!("../fixtures/atsu/reader.json");
        assert!(page_urls("ch_1", serde_json::from_str(reader).unwrap()).is_err());
        assert!(chapter_entries(
            "../another-id",
            serde_json::from_str(include_str!("../fixtures/atsu/chapters.json")).unwrap()
        )
        .is_err());
        for path in [
            "https://other.example/image.avif",
            "/static/pages/group1/ch_1/10.avif",
            "/static/pages/group1/ch_2/../image.avif",
            "/static/pages/group1/ch_2/page%2fescape.avif",
        ] {
            let changed = reader.replace("/static/pages/group1/ch_2/10.avif", path);
            assert!(
                page_urls("ch_2", serde_json::from_str(&changed).unwrap()).is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn atsu_validates_series_and_reader_routes() -> Result<()> {
        let url = Url::parse("https://atsu.moe/manga/S_42/?ref=example")?;
        assert_eq!(Atsu::series_id(&url).as_deref(), Some("S_42"));
        let url = Url::parse("https://atsu.moe/read/S_42/ch_2")?;
        assert_eq!(Atsu::chapter_id(&url).as_deref(), Some("ch_2"));
        for raw in [
            "http://atsu.moe/read/S_42/ch_2",
            "https://atsu.moe.example/read/S_42/ch_2",
            "https://atsu.moe:444/read/S_42/ch_2",
            "https://user@atsu.moe/read/S_42/ch_2",
            "https://atsu.moe/read/S_42//ch_2",
            "https://atsu.moe/read/S_42/ch_2/extra",
            "https://atsu.moe/read/S_42/ch%2f2",
        ] {
            assert!(Atsu::chapter_id(&Url::parse(raw)?).is_none(), "{raw}");
        }
        Ok(())
    }
}
