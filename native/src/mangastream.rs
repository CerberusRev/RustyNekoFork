//! Reusable config-driven WordPress MangaStream HTML template engine.
//!
//! Provenance: CSS selectors and image attribute priority follow HaruNeko's
//! `WordPressMangaStream` decorator at pinned revision
//! `835ca75c378c1ffb7230f098c2b65199e51c105b` (see `docs/HARUNEKO.md`).
//! All parsing is pure Rust with no script execution; browser verification
//! interstitials stop immediately.

use crate::{
    chapters::RemoteChapter,
    connector::validate_site_response_for,
    provider::Source,
    search::{SearchHit, SearchMode},
};
use anyhow::{ensure, Context, Result};
use reqwest::{header, Client, RequestBuilder, Url};
use scraper::{ElementRef, Html, Selector};
use serde::Deserialize;
use std::{collections::HashSet, future::Future, marker::PhantomData};

const MAX_HTML_BYTES: usize = 8 * 1024 * 1024;
const READER_SELECTOR: &str = "div:is(#readarea, #readerarea, .reader-area)";
const READER_IMAGE_SELECTOR: &str = r#"img[src]:not([src=""])"#;

pub const DEFAULT_CHAPTER_SELECTOR: &str = "div#chapterlist ul li div.eph-num a:last-of-type";
pub const LINKED_CHAPTER_SELECTOR: &str = "div#chapterlist ul li a[href]";

/// How a MangaStream site performs title search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchStrategy {
    /// Query `GET /?s=<query>` (returns `div.bs div.bsx` cards with covers).
    WpSearch,
    /// Fetch the single-page `list_path` catalog (e.g. `/manga/?list`) and filter locally.
    ListMode,
}

/// Configuration describing a single WordPress MangaStream site.
#[derive(Clone, Copy, Debug)]
pub struct SiteConfig {
    pub name: &'static str,
    pub host: &'static str,
    /// Path prefix for series pages, including leading and trailing slash (e.g. `"/manga/"`).
    pub series_prefix: &'static str,
    /// Single-page list-mode catalog path (e.g. `"/manga/list-mode/"` or `"/manga/?list"`).
    pub list_path: &'static str,
    pub search_strategy: SearchStrategy,
    /// CSS selector for chapter anchors inside a series page.
    pub chapter_selector: &'static str,
    /// Extra HTTPS image hosts allowed in addition to `host`.
    pub image_hosts: &'static [&'static str],
    /// Leading-dot HTTPS host suffixes allowed for sharded CDNs (e.g. `".sushiscan.net"`).
    pub image_host_suffixes: &'static [&'static str],
    /// Case-insensitive path substrings excluded from chapter pages (e.g. ad/credit banners).
    pub exclude_path_substrings: &'static [&'static str],
}

pub trait MangaStreamSite {
    const CONFIG: SiteConfig;
}

/// Generic `Source` adapter for any configured MangaStream site.
pub struct MangaStream<S: MangaStreamSite>(PhantomData<S>);

impl<S: MangaStreamSite> Source for MangaStream<S> {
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
        search_site(client, &S::CONFIG, query, limit).await
    }

    async fn chapters<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        _id: &str,
        _language: Option<&str>,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<RemoteChapter>> {
        let config = &S::CONFIG;
        ensure!(
            series_id_for(config, url).is_some(),
            "invalid {} series URL",
            config.name
        );
        let referer = site_home(config)?;
        let request = client.get(url.clone()).header(header::REFERER, referer);
        let body = read_html(request).await?;
        parse_chapters(&body, url, config)
    }

    async fn pages<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        _id: &str,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>> {
        let config = &S::CONFIG;
        ensure!(
            chapter_id_for(config, url).is_some(),
            "invalid {} chapter URL",
            config.name
        );
        let referer = site_home(config)?;
        let request = client.get(url.clone()).header(header::REFERER, referer);
        let body = read_html(request).await?;
        parse_pages(&body, url, config)
    }
}

pub struct RackusSite;
impl MangaStreamSite for RackusSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "Rackus",
        host: "rackusreads.com",
        series_prefix: "/manga/",
        list_path: "/manga/list-mode/",
        search_strategy: SearchStrategy::WpSearch,
        chapter_selector: DEFAULT_CHAPTER_SELECTOR,
        image_hosts: &[],
        image_host_suffixes: &[],
        exclude_path_substrings: &[],
    };
}
pub type Rackus = MangaStream<RackusSite>;

pub struct ThunderScansSite;
impl MangaStreamSite for ThunderScansSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "ThunderScans",
        host: "en-thunderscans.com",
        series_prefix: "/comics/",
        list_path: "/comics/list-mode/",
        search_strategy: SearchStrategy::WpSearch,
        chapter_selector: LINKED_CHAPTER_SELECTOR,
        image_hosts: &[],
        image_host_suffixes: &[],
        exclude_path_substrings: &[],
    };
}
pub type ThunderScans = MangaStream<ThunderScansSite>;

pub struct LELMangaSite;
impl MangaStreamSite for LELMangaSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "LELManga",
        host: "www.lelmanga.com",
        series_prefix: "/manga/",
        list_path: "/manga/list-mode/",
        search_strategy: SearchStrategy::WpSearch,
        chapter_selector: DEFAULT_CHAPTER_SELECTOR,
        image_hosts: &[],
        image_host_suffixes: &[],
        exclude_path_substrings: &[],
    };
}
pub type LELManga = MangaStream<LELMangaSite>;

pub struct SushiScansSite;
impl MangaStreamSite for SushiScansSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "SushiScans",
        host: "sushiscan.net",
        series_prefix: "/catalogue/",
        list_path: "/catalogue/list-mode/",
        search_strategy: SearchStrategy::WpSearch,
        chapter_selector: DEFAULT_CHAPTER_SELECTOR,
        image_hosts: &[],
        image_host_suffixes: &[".sushiscan.net"],
        exclude_path_substrings: &[],
    };
}
pub type SushiScans = MangaStream<SushiScansSite>;

pub struct KomikStationSite;
impl MangaStreamSite for KomikStationSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "KomikStation",
        host: "komikstation.org",
        series_prefix: "/manga/",
        list_path: "/manga/?list",
        search_strategy: SearchStrategy::ListMode,
        chapter_selector: DEFAULT_CHAPTER_SELECTOR,
        image_hosts: &["img.klikcdn.com"],
        image_host_suffixes: &[".klikcdn.com"],
        exclude_path_substrings: &[],
    };
}
pub type KomikStation = MangaStream<KomikStationSite>;

fn site_home(config: &SiteConfig) -> Result<String> {
    Ok(format!("https://{}/", config.host))
}

fn is_site_origin(config: &SiteConfig, url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(config.host)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

fn valid_slug(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && !segment.contains(['/', '\\', '?', '#'])
        && !segment.chars().any(char::is_control)
}

pub fn series_id_for(config: &SiteConfig, url: &Url) -> Option<String> {
    if !is_site_origin(config, url) {
        return None;
    }
    let rest = url.path().strip_prefix(config.series_prefix)?;
    let slug = rest.strip_suffix('/').unwrap_or(rest);
    valid_slug(slug).then(|| slug.to_owned())
}

pub fn chapter_id_for(config: &SiteConfig, url: &Url) -> Option<String> {
    if !is_site_origin(config, url) {
        return None;
    }
    let path = url.path().strip_prefix('/')?;
    let slug = path.strip_suffix('/').unwrap_or(path);
    let prefix_segment = config.series_prefix.trim_matches('/');
    if !valid_slug(slug)
        || slug == prefix_segment
        || matches!(
            slug,
            "manga" | "comics" | "series" | "catalogue" | "wp-admin" | "wp-content" | "wp-includes"
        )
    {
        return None;
    }
    Some(format!("/{slug}/"))
}

async fn search_site(
    client: &Client,
    config: &SiteConfig,
    query: &str,
    limit: usize,
) -> Result<Vec<SearchHit>> {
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
    let home = site_home(config)?;
    match config.search_strategy {
        SearchStrategy::WpSearch => {
            let url = Url::parse_with_params(&home, &[("s", query)])?;
            let (body, final_url) = fetch_site_html(client, url, &home, config).await?;
            parse_search_results(&body, &final_url, config, limit)
        }
        SearchStrategy::ListMode => {
            let url = Url::parse(&home)?.join(config.list_path)?;
            let (body, final_url) = fetch_site_html(client, url, &home, config).await?;
            let query_lower = query.to_ascii_lowercase();
            let mut hits = parse_catalog(&body, &final_url, config)?;
            hits.retain(|hit| hit.title.to_ascii_lowercase().contains(&query_lower));
            hits.truncate(limit);
            Ok(hits)
        }
    }
}

async fn fetch_site_html(
    client: &Client,
    url: Url,
    referer: &str,
    config: &SiteConfig,
) -> Result<(String, Url)> {
    ensure!(
        is_site_origin(config, &url),
        "invalid {} request URL",
        config.name
    );
    let mut response = client
        .get(url.clone())
        .header(header::REFERER, referer)
        .send()
        .await
        .map_err(reqwest::Error::without_url)
        .with_context(|| format!("request {} HTML", config.name))?;
    let final_url = response.url().clone();
    ensure!(
        is_site_origin(config, &final_url),
        "unexpected {} redirect to another host",
        config.name
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len().saturating_add(chunk.len()) <= MAX_HTML_BYTES,
            "{} HTML response is too large",
            config.name
        );
        bytes.extend_from_slice(&chunk);
    }
    let body = String::from_utf8_lossy(&bytes).into_owned();
    validate_site_response_for(config.name, &body)?;
    ensure!(
        response.status().is_success(),
        "{} returned HTTP {}",
        config.name,
        response.status()
    );
    Ok((body, final_url))
}

/// Parse WordPress MangaStream `/?s=<query>` search cards (`div.bs div.bsx a`).
pub fn parse_search_results(
    body: &str,
    base: &Url,
    config: &SiteConfig,
    limit: usize,
) -> Result<Vec<SearchHit>> {
    validate_site_response_for(config.name, body)?;
    let document = Html::parse_document(body);
    let links = Selector::parse("div.bs div.bsx a[href]").expect("static CSS selector");
    let title_sel = Selector::parse("div.tt").expect("static CSS selector");
    let img_sel = Selector::parse("img").expect("static CSS selector");
    let mut seen = HashSet::new();
    let mut hits = Vec::new();

    for link in document.select(&links) {
        let Some(href) = link.value().attr("href") else {
            continue;
        };
        let Some(url) = site_link(base, href, config) else {
            continue;
        };
        if series_id_for(config, &url).is_none() || !seen.insert(url.clone()) {
            continue;
        }
        let title = link
            .select(&title_sel)
            .next()
            .map(|el| collapse_whitespace(&el.text().collect::<String>()))
            .filter(|t| !t.is_empty())
            .or_else(|| {
                link.value()
                    .attr("title")
                    .map(collapse_whitespace)
                    .filter(|t| !t.is_empty())
            })
            .unwrap_or_else(|| collapse_whitespace(&link.text().collect::<String>()));
        if title.is_empty() {
            continue;
        }
        let cover = link
            .select(&img_sel)
            .next()
            .and_then(|img| cover_link(img, base));
        hits.push(SearchHit::from_urls(title, url, cover));
        if hits.len() >= limit {
            break;
        }
    }
    Ok(hits)
}

/// Parse a MangaStream single-page list-mode catalog (`/manga/list-mode/`).
#[allow(dead_code)]
pub fn parse_catalog(body: &str, base: &Url, config: &SiteConfig) -> Result<Vec<SearchHit>> {
    validate_site_response_for(config.name, body)?;
    let document = Html::parse_document(body);
    let links =
        Selector::parse("div#content div.soralist ul li a.series").expect("static CSS selector");
    let mut seen = HashSet::new();

    Ok(document
        .select(&links)
        .filter_map(|link| {
            let url = site_link(base, link.value().attr("href")?, config)?;
            series_id_for(config, &url)?;
            let title = collapse_whitespace(&link.text().collect::<String>());
            if title.is_empty() || !seen.insert(url.clone()) {
                return None;
            }
            Some(SearchHit::from_urls(title, url, None))
        })
        .collect())
}

/// Parse chapter entries from a MangaStream series page.
pub fn parse_chapters(body: &str, base: &Url, config: &SiteConfig) -> Result<Vec<RemoteChapter>> {
    validate_site_response_for(config.name, body)?;
    let document = Html::parse_document(body);
    let links = Selector::parse(config.chapter_selector)
        .map_err(|_| anyhow::anyhow!("invalid chapter selector for {}", config.name))?;
    let numbers = Selector::parse("span.chapternum").expect("static CSS selector");
    let dates = Selector::parse("span.chapterdate").expect("static CSS selector");
    let mut seen = HashSet::new();

    Ok(document
        .select(&links)
        .filter_map(|link| {
            let url = site_link(base, link.value().attr("href")?, config)?;
            let id = chapter_id_for(config, &url)?;
            let title = link
                .select(&numbers)
                .next()
                .map(|el| collapse_whitespace(&el.text().collect::<String>()))
                .filter(|t| !t.is_empty())?;
            if !seen.insert(url.clone()) {
                return None;
            }
            let published_at = link
                .select(&dates)
                .next()
                .map(|el| collapse_whitespace(&el.text().collect::<String>()))
                .filter(|d| !d.is_empty());
            Some(RemoteChapter {
                id,
                title,
                url,
                published_at,
                mangadex: None,
            })
        })
        .collect())
}

/// Parse ordered page image URLs from a MangaStream chapter page using static
/// HTML images, reader-scoped `<noscript>` fallback, or static `ts_reader.run`
/// JSON (no script execution).
pub fn parse_pages(body: &str, base: &Url, config: &SiteConfig) -> Result<Vec<Url>> {
    validate_site_response_for(config.name, body)?;
    let document = Html::parse_document(body);
    let reader_images = Selector::parse(&format!("{READER_SELECTOR} {READER_IMAGE_SELECTOR}"))
        .expect("static CSS selector");

    let mut pages: Vec<Url> = document
        .select(&reader_images)
        .filter_map(|image| page_link_from_img(image, base, config))
        .collect();
    dedup_urls(&mut pages);

    // Some MangaStream themes (e.g. LELManga) SSR-preload a single resized page
    // outside `<noscript>` while placing the full-resolution page list inside
    // reader-scoped `<noscript>` and/or static `ts_reader.run` JSON. Prefer the
    // richer full page list when available (without executing any scripts).
    let fallback =
        Selector::parse(&format!("{READER_SELECTOR} noscript")).expect("static CSS selector");
    let images = Selector::parse(READER_IMAGE_SELECTOR).expect("static CSS selector");
    let mut noscript_pages = Vec::new();
    for element in document.select(&fallback) {
        let fragment = Html::parse_fragment(&element.text().collect::<String>());
        noscript_pages.extend(
            fragment
                .select(&images)
                .filter_map(|image| page_link_from_img(image, base, config)),
        );
    }
    dedup_urls(&mut noscript_pages);
    if noscript_pages.len() > pages.len() {
        pages = noscript_pages;
    }

    let scripts = Selector::parse("script").expect("static CSS selector");
    for script in document.select(&scripts) {
        let text = script.text().collect::<String>();
        let mut ts_pages: Vec<Url> = extract_ts_reader_images(&text)
            .into_iter()
            .filter_map(|raw| allowed_page_url(base, &raw, config))
            .collect();
        dedup_urls(&mut ts_pages);
        if ts_pages.len() > pages.len() {
            pages = ts_pages;
            break;
        }
    }

    ensure!(!pages.is_empty(), "no static {} pages found", config.name);
    Ok(pages)
}

fn dedup_urls(urls: &mut Vec<Url>) {
    let mut seen = HashSet::new();
    urls.retain(|url| seen.insert(url.clone()));
}

#[derive(Deserialize)]
struct TsReaderPayload {
    #[serde(default)]
    sources: Vec<TsReaderSource>,
}

#[derive(Deserialize)]
struct TsReaderSource {
    #[serde(default)]
    images: Vec<String>,
}

/// Extract image strings from a static `ts_reader.run({ ... })` JSON literal
/// embedded in a `<script>` block without executing any JavaScript.
fn extract_ts_reader_images(script: &str) -> Vec<String> {
    let Some(start) = script.find("ts_reader.run(") else {
        return Vec::new();
    };
    let after = &script[start + "ts_reader.run(".len()..];
    let Some(brace_offset) = after.find('{') else {
        return Vec::new();
    };
    let json_slice = &after[brace_offset..];
    let Some(end) = balanced_json_object_end(json_slice) else {
        return Vec::new();
    };
    let Ok(payload) = serde_json::from_str::<TsReaderPayload>(&json_slice[..=end]) else {
        return Vec::new();
    };
    payload
        .sources
        .into_iter()
        .find(|source| !source.images.is_empty())
        .map(|source| source.images)
        .unwrap_or_default()
}

fn balanced_json_object_end(input: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (idx, byte) in input.bytes().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn page_link_from_img(image: ElementRef<'_>, base: &Url, config: &SiteConfig) -> Option<Url> {
    let raw = ["data-lazy-src", "data-src", "original", "src"]
        .into_iter()
        .filter_map(|attribute| image.value().attr(attribute))
        .map(str::trim)
        .find(|value| !value.is_empty())?;
    allowed_page_url(base, raw, config)
}

fn cover_link(image: ElementRef<'_>, base: &Url) -> Option<Url> {
    let raw = ["data-lazy-src", "data-src", "original", "src"]
        .into_iter()
        .filter_map(|attribute| image.value().attr(attribute))
        .map(str::trim)
        .find(|value| !value.is_empty() && !value.starts_with("data:"))?;
    https_link(base, raw)
}

fn allowed_page_url(base: &Url, raw: &str, config: &SiteConfig) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") {
        return None;
    }
    let url = https_link(base, trimmed)?;
    let path_lower = url.path().to_ascii_lowercase();
    if path_lower.ends_with(".svg") {
        return None;
    }
    if config
        .exclude_path_substrings
        .iter()
        .any(|needle| path_lower.contains(&needle.to_ascii_lowercase()))
    {
        return None;
    }
    let host = url.host_str()?;
    let allowed = url.origin() == base.origin()
        || host == config.host
        || config.image_hosts.contains(&host)
        || config
            .image_host_suffixes
            .iter()
            .any(|suffix| host.ends_with(suffix));
    allowed.then_some(url)
}

fn https_link(base: &Url, raw: &str) -> Option<Url> {
    let mut url = base.join(raw.trim()).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}

fn site_link(base: &Url, raw: &str, config: &SiteConfig) -> Option<Url> {
    let mut url = https_link(base, raw)?;
    url.set_query(None);
    (is_site_origin(config, &url) && url.origin() == base.origin()).then_some(url)
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_CONFIG: SiteConfig = SiteConfig {
        name: "TestMangaStream",
        host: "comics.example",
        series_prefix: "/manga/",
        list_path: "/manga/list-mode/",
        search_strategy: SearchStrategy::WpSearch,
        chapter_selector: DEFAULT_CHAPTER_SELECTOR,
        image_hosts: &["pages.example"],
        image_host_suffixes: &[],
        exclude_path_substrings: &["00-FL-creds"],
    };

    const LOCKED_CONFIG: SiteConfig = SiteConfig {
        chapter_selector: LINKED_CHAPTER_SELECTOR,
        ..TEST_CONFIG
    };

    #[test]
    fn mangastream_pipeline_preserves_ids_titles_and_page_order() -> Result<()> {
        let catalog_url = Url::parse("https://comics.example/manga/list-mode/")?;
        let manga = parse_catalog(
            include_str!("../fixtures/mangastream/catalog.html"),
            &catalog_url,
            &TEST_CONFIG,
        )?;
        assert_eq!(
            manga
                .iter()
                .map(|hit| hit.title.as_str())
                .collect::<Vec<_>>(),
            ["Cobalt & Library", "Tidal Archive"]
        );
        let series_url = Url::parse(&manga[0].url)?;
        assert_eq!(
            series_url.as_str(),
            "https://comics.example/manga/cobalt-library/"
        );
        let releases = parse_chapters(
            include_str!("../fixtures/mangastream/series.html"),
            &series_url,
            &TEST_CONFIG,
        )?;
        assert_eq!(
            releases
                .iter()
                .map(|chapter| chapter.id.as_str())
                .collect::<Vec<_>>(),
            ["/cobalt-library-chapter-12/", "/cobalt-library-chapter-2/"]
        );
        assert_eq!(releases[0].title, "Chapter 12 – The Door");
        assert_eq!(releases[0].published_at.as_deref(), Some("Yesterday"));
        assert!(releases[0].url.query().is_none());
        let images = parse_pages(
            include_str!("../fixtures/mangastream/chapter.html"),
            &releases[0].url,
            &TEST_CONFIG,
        )?;
        assert_eq!(
            images.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://pages.example/10.webp?version=2",
                "https://comics.example/media/2.webp",
                "https://comics.example/cobalt-library-chapter-12/relative.webp",
                "https://comics.example/media/last.webp",
            ]
        );
        Ok(())
    }

    #[test]
    fn mangastream_search_extracts_covers_and_deduplicates() -> Result<()> {
        let search_url = Url::parse("https://comics.example/?s=cobalt")?;
        let hits = parse_search_results(
            include_str!("../fixtures/mangastream/search.html"),
            &search_url,
            &TEST_CONFIG,
            10,
        )?;
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Cobalt & Library");
        assert_eq!(
            hits[0].cover_url.as_deref(),
            Some("https://comics.example/wp-content/uploads/cobalt.webp")
        );
        assert_eq!(hits[1].title, "Tidal Archive");
        assert_eq!(
            hits[1].cover_url.as_deref(),
            Some("https://pages.example/covers/tidal.jpg")
        );
        Ok(())
    }

    #[test]
    fn mangastream_reads_noscript_and_ts_reader_fallbacks_in_order() -> Result<()> {
        let base = Url::parse("https://comics.example/chapter/")?;
        let noscript_images = parse_pages(
            include_str!("../fixtures/mangastream/chapter-noscript.html"),
            &base,
            &TEST_CONFIG,
        )?;
        assert_eq!(
            noscript_images.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://pages.example/10.jpg?w=1000&format=jpg",
                "https://comics.example/media/2.jpg",
            ]
        );

        let ts_images = parse_pages(
            include_str!("../fixtures/mangastream/chapter-ts-reader.html"),
            &base,
            &TEST_CONFIG,
        )?;
        assert_eq!(
            ts_images.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://comics.example/wp-content/uploads/ch52/01.webp",
                "https://pages.example/ch52/02.webp?v=1",
                "https://comics.example/wp-content/uploads/ch52/03.webp",
            ]
        );
        Ok(())
    }

    #[test]
    fn mangastream_skips_locked_chapters_without_href_and_collapses_whitespace() -> Result<()> {
        let base = Url::parse("https://comics.example/manga/cobalt-library/")?;
        let chapters = parse_chapters(
            include_str!("../fixtures/mangastream/series-locked.html"),
            &base,
            &LOCKED_CONFIG,
        )?;
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "Chapter 52");
        assert_eq!(
            chapters[0].published_at.as_deref(),
            Some("December 10, 2026")
        );
        assert_eq!(chapters[1].title, "Chapter 51");
        assert_eq!(chapters[1].id, "/cobalt-library-chapter-51/");
        Ok(())
    }

    #[test]
    fn mangastream_stops_at_challenges_and_missing_static_pages() -> Result<()> {
        let base = Url::parse("https://comics.example/chapter/")?;
        let challenge = "<title>Just a moment</title>";
        assert!(parse_catalog(challenge, &base, &TEST_CONFIG).is_err());
        assert!(parse_search_results(challenge, &base, &TEST_CONFIG, 5).is_err());
        assert!(parse_chapters(challenge, &base, &TEST_CONFIG).is_err());
        assert!(parse_pages(challenge, &base, &TEST_CONFIG).is_err());
        assert!(parse_pages(
            r#"<script>const images = ['/page.webp'];</script>"#,
            &base,
            &TEST_CONFIG
        )
        .is_err());
        Ok(())
    }

    #[test]
    fn registered_sites_validate_routes_strictly() -> Result<()> {
        assert_eq!(
            Rackus::series_id(&Url::parse(
                "https://rackusreads.com/manga/a-streamer-in-the-past/"
            )?)
            .as_deref(),
            Some("a-streamer-in-the-past")
        );
        assert_eq!(
            ThunderScans::series_id(&Url::parse(
                "https://en-thunderscans.com/comics/sample-title/"
            )?)
            .as_deref(),
            Some("sample-title")
        );
        assert!(ThunderScans::series_id(&Url::parse(
            "https://en-thunderscans.com/manga/wrong-prefix/"
        )?)
        .is_none());
        assert!(Rackus::chapter_id(&Url::parse("https://rackusreads.com/manga/")?).is_none());
        assert!(
            Rackus::chapter_id(&Url::parse("http://rackusreads.com/sample-chapter-1/")?).is_none()
        );
        assert!(Rackus::chapter_id(&Url::parse(
            "https://rackusreads.com.example/sample-chapter-1/"
        )?)
        .is_none());
        Ok(())
    }

    #[test]
    fn mangastream_prefers_full_noscript_list_over_single_ssr_preview() -> Result<()> {
        let base = Url::parse("https://comics.example/chapter-1/")?;
        let html = r#"
            <div id="readerarea">
              <img class="ts-main-image lm-ssr" src="https://comics.example/001-w900.webp">
              <noscript>
                <p><img src="https://comics.example/001.webp"></p>
                <p><img src="https://comics.example/002.webp"></p>
                <p><img src="https://comics.example/003.webp"></p>
              </noscript>
            </div>
        "#;
        let images = parse_pages(html, &base, &TEST_CONFIG)?;
        assert_eq!(
            images.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://comics.example/001.webp",
                "https://comics.example/002.webp",
                "https://comics.example/003.webp",
            ]
        );
        Ok(())
    }
}
