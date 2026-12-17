//! Reusable config-driven WordPress Madara HTML + AJAX template engine.
//!
//! Provenance: CSS selectors, AJAX chapter endpoints (`ajax/chapters/` and
//! `wp-admin/admin-ajax.php`), single-pager `?style=list` detection, and image
//! attribute priority follow HaruNeko's `WordPressMadara` decorator at pinned
//! revision `835ca75c378c1ffb7230f098c2b65199e51c105b` (see `docs/HARUNEKO.md`).
//! All parsing is pure Rust with strict HTTPS/host validation and anti-bot stops.

use crate::{
    chapters::RemoteChapter,
    connector::validate_site_response_for,
    provider::Source,
    search::{SearchHit, SearchMode},
};
use anyhow::{ensure, Context, Result};
use reqwest::{header, Client, RequestBuilder, Url};
use scraper::{ElementRef, Html, Selector};
use std::{collections::HashSet, future::Future, marker::PhantomData};

const MAX_HTML_BYTES: usize = 8 * 1024 * 1024;

/// How a Madara site publishes its chapter list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ChapterMode {
    /// Chapters are embedded directly in the series page HTML.
    Html,
    /// Chapters are fetched via `POST <series_url>/ajax/chapters/` (HaruNeko `ChaptersSinglePageAJAXv2`).
    AjaxV2,
    /// Chapters are fetched via `POST /wp-admin/admin-ajax.php` with `action=manga_get_chapters&manga=<post_id>`.
    AjaxV1,
}

/// Configuration describing a single WordPress Madara site.
#[derive(Clone, Copy, Debug)]
pub struct SiteConfig {
    pub name: &'static str,
    pub host: &'static str,
    /// Path prefix for series and chapter URLs, e.g. `"/manga/"` or `"/comic/"`.
    pub series_prefix: &'static str,
    pub chapter_mode: ChapterMode,
    /// Extra HTTPS image hosts allowed in addition to `host`.
    pub image_hosts: &'static [&'static str],
    /// Leading-dot HTTPS host suffixes allowed for sharded CDNs (e.g. `".cdnformanga.xyz"`).
    pub image_host_suffixes: &'static [&'static str],
}

pub trait MadaraSite {
    const CONFIG: SiteConfig;
}

/// Generic `Source` adapter for any configured WordPress Madara site.
pub struct Madara<S: MadaraSite>(PhantomData<S>);

impl<S: MadaraSite> Source for Madara<S> {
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
        match config.chapter_mode {
            ChapterMode::Html => {
                let referer = site_home(config);
                let request = client.get(url.clone()).header(header::REFERER, referer);
                let body = read_html(request).await?;
                parse_chapters(&body, url, id, config)
            }
            ChapterMode::AjaxV2 => {
                let ajax_url = ajax_v2_chapters_url(url)?;
                let request = client
                    .post(ajax_url.clone())
                    .header(header::REFERER, url.as_str())
                    .header("x-requested-with", "XMLHttpRequest");
                let body = read_html(request).await?;
                parse_chapters(&body, &ajax_url, id, config)
            }
            ChapterMode::AjaxV1 => {
                let referer = site_home(config);
                let request = client.get(url.clone()).header(header::REFERER, referer);
                let series_body = read_html(request).await?;
                validate_site_response_for(config.name, &series_body)?;
                let post_id = extract_post_id(&series_body).with_context(|| {
                    format!("missing {} post ID for AJAX chapters", config.name)
                })?;
                let ajax_url =
                    Url::parse(&format!("https://{}/wp-admin/admin-ajax.php", config.host))?;
                let (ajax_body, final_url) = fetch_site_post_form(
                    client,
                    ajax_url,
                    &[("action", "manga_get_chapters"), ("manga", &post_id)],
                    url.as_str(),
                    config,
                )
                .await?;
                parse_chapters(&ajax_body, &final_url, id, config)
            }
        }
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
        let referer = site_home(config);
        let request = client.get(url.clone()).header(header::REFERER, &referer);
        let body = read_html(request).await?;
        validate_site_response_for(config.name, &body)?;

        if has_single_pager(&body) && !has_style_list_query(url) {
            let mut list_url = url.clone();
            list_url.query_pairs_mut().append_pair("style", "list");
            let (list_body, final_url) =
                fetch_site_get(client, list_url, url.as_str(), config).await?;
            return parse_pages(&list_body, &final_url, config);
        }
        parse_pages(&body, url, config)
    }
}

pub struct LHTranslationSite;
impl MadaraSite for LHTranslationSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "LHTranslation",
        host: "lhtranslation.net",
        series_prefix: "/manga/",
        chapter_mode: ChapterMode::AjaxV2,
        image_hosts: &[],
        image_host_suffixes: &[],
    };
}
pub type LHTranslation = Madara<LHTranslationSite>;

pub struct ManhuaHotSite;
impl MadaraSite for ManhuaHotSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "ManhuaHot",
        host: "manhuahot.com",
        series_prefix: "/manga/",
        chapter_mode: ChapterMode::Html,
        image_hosts: &["cdn.manhuahot.com"],
        image_host_suffixes: &[],
    };
}
pub type ManhuaHot = Madara<ManhuaHotSite>;

pub struct MangaSushiSite;
impl MadaraSite for MangaSushiSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "MangaSushi",
        host: "mangasushi.org",
        series_prefix: "/manga/",
        chapter_mode: ChapterMode::AjaxV2,
        image_hosts: &[],
        image_host_suffixes: &[],
    };
}
pub type MangaSushi = Madara<MangaSushiSite>;

pub struct AquaMangaSite;
impl MadaraSite for AquaMangaSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "AquaManga",
        host: "aquamanga.io",
        series_prefix: "/manga/",
        chapter_mode: ChapterMode::AjaxV2,
        image_hosts: &[],
        image_host_suffixes: &[],
    };
}
pub type AquaManga = Madara<AquaMangaSite>;

pub struct LilyMangaSite;
impl MadaraSite for LilyMangaSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "LilyManga",
        host: "lilymanga.net",
        series_prefix: "/comic/",
        chapter_mode: ChapterMode::AjaxV2,
        image_hosts: &[],
        image_host_suffixes: &[],
    };
}
pub type LilyManga = Madara<LilyMangaSite>;

pub struct GDScansSite;
impl MadaraSite for GDScansSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "GDScans",
        host: "gdscans.com",
        series_prefix: "/manga/",
        chapter_mode: ChapterMode::AjaxV2,
        image_hosts: &[],
        image_host_suffixes: &[],
    };
}
pub type GDScans = Madara<GDScansSite>;

pub struct MangaEclipseSite;
impl MadaraSite for MangaEclipseSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "MangaEclipse",
        host: "mangaeclipse.com",
        series_prefix: "/manga/",
        chapter_mode: ChapterMode::Html,
        image_hosts: &[],
        image_host_suffixes: &[],
    };
}
pub type MangaEclipse = Madara<MangaEclipseSite>;

pub struct MangaOwlSite;
impl MadaraSite for MangaOwlSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "MangaOwl",
        host: "mangaowl.io",
        series_prefix: "/read-1/",
        chapter_mode: ChapterMode::AjaxV2,
        image_hosts: &[],
        image_host_suffixes: &[],
    };
}
pub type MangaOwl = Madara<MangaOwlSite>;

pub struct TarotScansSite;
impl MadaraSite for TarotScansSite {
    const CONFIG: SiteConfig = SiteConfig {
        name: "TarotScans",
        host: "www.tarotscans.com",
        series_prefix: "/manga/",
        chapter_mode: ChapterMode::AjaxV2,
        image_hosts: &["cdn1.cdnformanga.xyz"],
        image_host_suffixes: &[".cdnformanga.xyz"],
    };
}
pub type TarotScans = Madara<TarotScansSite>;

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
    valid_segment(slug).then(|| slug.to_owned())
}

pub fn chapter_parts_for<'a>(config: &SiteConfig, url: &'a Url) -> Option<(&'a str, String)> {
    if !is_site_origin(config, url) {
        return None;
    }
    let rest = url.path().strip_prefix(config.series_prefix)?;
    let trimmed = rest.strip_suffix('/').unwrap_or(rest);
    let segments: Vec<_> = trimmed.split('/').collect();
    if !(2..=3).contains(&segments.len()) {
        return None;
    }
    if segments
        .iter()
        .any(|seg| !valid_segment(seg) || seg.eq_ignore_ascii_case("ajax"))
    {
        return None;
    }
    Some((segments[0], segments[1..].join("/")))
}

pub fn chapter_id_for(config: &SiteConfig, url: &Url) -> Option<String> {
    Some(chapter_parts_for(config, url)?.1)
}

fn ajax_v2_chapters_url(series_url: &Url) -> Result<Url> {
    let mut url = series_url.clone();
    url.set_query(None);
    url.set_fragment(None);
    let path = url.path().trim_end_matches('/');
    url.set_path(&format!("{path}/ajax/chapters/"));
    Ok(url)
}

fn has_style_list_query(url: &Url) -> bool {
    url.query_pairs()
        .any(|(key, value)| key == "style" && value == "list")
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
    let home = site_home(config);
    let url = Url::parse_with_params(&home, &[("s", query), ("post_type", "wp-manga")])?;
    let (body, final_url) = fetch_site_get(client, url, &home, config).await?;
    parse_search_results(&body, &final_url, config, limit)
}

async fn fetch_site_get(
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
    let request = client.get(url).header(header::REFERER, referer);
    send_checked_html(request, config).await
}

async fn fetch_site_post_form(
    client: &Client,
    url: Url,
    form: &[(&str, &str)],
    referer: &str,
    config: &SiteConfig,
) -> Result<(String, Url)> {
    ensure!(
        is_site_origin(config, &url),
        "invalid {} AJAX URL",
        config.name
    );
    let request = client
        .post(url)
        .header(header::REFERER, referer)
        .header("x-requested-with", "XMLHttpRequest")
        .form(form);
    send_checked_html(request, config).await
}

async fn send_checked_html(request: RequestBuilder, config: &SiteConfig) -> Result<(String, Url)> {
    let mut response = request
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

/// Parse Madara search cards (`/?s=<query>&post_type=wp-manga`).
pub fn parse_search_results(
    body: &str,
    base: &Url,
    config: &SiteConfig,
    limit: usize,
) -> Result<Vec<SearchHit>> {
    validate_site_response_for(config.name, body)?;
    let document = Html::parse_document(body);
    let cards = Selector::parse("div.c-tabs-item__content, div.page-item-detail")
        .expect("static CSS selector");
    let post_title_links = Selector::parse(
        "div.post-title h3 a, div.post-title h4 a, div.post-title h5 a, div.post-title a",
    )
    .expect("static CSS selector");
    let thumb_links =
        Selector::parse("div.tab-thumb a, div.item-thumb a").expect("static CSS selector");
    let images =
        Selector::parse("div.tab-thumb img, div.item-thumb img").expect("static CSS selector");
    let mut seen = HashSet::new();
    let mut hits = Vec::new();

    for card in document.select(&cards) {
        let Some(anchor) = card
            .select(&post_title_links)
            .next()
            .or_else(|| card.select(&thumb_links).next())
        else {
            continue;
        };
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let Some(url) = site_link(base, href, config) else {
            continue;
        };
        if series_id_for(config, &url).is_none() || !seen.insert(url.clone()) {
            continue;
        }
        let title = collapse_whitespace(&anchor.text().collect::<String>());
        let title = if title.is_empty() {
            anchor
                .value()
                .attr("title")
                .map(collapse_whitespace)
                .unwrap_or_default()
        } else {
            title
        };
        if title.is_empty() {
            continue;
        }
        let cover = card
            .select(&images)
            .next()
            .and_then(|img| cover_link(img, base));
        hits.push(SearchHit::from_urls(title, url, cover));
        if hits.len() >= limit {
            break;
        }
    }
    Ok(hits)
}

/// Extract the numeric WordPress post ID from a Madara series page (used for AJAX v1).
pub fn extract_post_id(body: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let holder =
        Selector::parse("div#manga-chapters-holder[data-id]").expect("static CSS selector");
    let rating = Selector::parse("input.rating-post-id[value]").expect("static CSS selector");
    let link = Selector::parse("a[data-post]").expect("static CSS selector");

    let candidate = document
        .select(&holder)
        .next()
        .and_then(|el| el.value().attr("data-id"))
        .or_else(|| {
            document
                .select(&rating)
                .next()
                .and_then(|el| el.value().attr("value"))
        })
        .or_else(|| {
            document
                .select(&link)
                .next()
                .and_then(|el| el.value().attr("data-post"))
        })?;
    let trimmed = candidate.trim();
    (!trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit())).then(|| trimmed.to_owned())
}

/// Parse Madara chapter items from either a series page or an AJAX chapter HTML fragment.
pub fn parse_chapters(
    body: &str,
    base: &Url,
    expected_series_id: &str,
    config: &SiteConfig,
) -> Result<Vec<RemoteChapter>> {
    validate_site_response_for(config.name, body)?;
    let document = Html::parse_document(body);
    let items = Selector::parse("li.wp-manga-chapter").expect("static CSS selector");
    let anchor_sel =
        Selector::parse(":scope > a, div.chapter-link a").expect("static CSS selector");
    let date_sel = Selector::parse("span.chapter-release-date").expect("static CSS selector");
    let new_tag_sel = Selector::parse("a[title]").expect("static CSS selector");
    let mut seen = HashSet::new();
    let mut chapters = Vec::new();

    for item in document.select(&items) {
        let Some(anchor) = item.select(&anchor_sel).next() else {
            continue;
        };
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let Some(url) = site_link(base, href, config) else {
            continue;
        };
        let Some((series_slug, chapter_id)) = chapter_parts_for(config, &url) else {
            continue;
        };
        if series_slug != expected_series_id || !seen.insert(url.clone()) {
            continue;
        }
        let title = collapse_whitespace(&anchor.text().collect::<String>());
        if title.is_empty() {
            continue;
        }
        let published_at = item.select(&date_sel).next().and_then(|el| {
            let text = collapse_whitespace(&el.text().collect::<String>());
            if !text.is_empty() {
                Some(text)
            } else {
                el.select(&new_tag_sel)
                    .next()
                    .and_then(|tag| tag.value().attr("title"))
                    .map(collapse_whitespace)
                    .filter(|t| !t.is_empty())
            }
        });
        chapters.push(RemoteChapter {
            id: chapter_id,
            title,
            url,
            published_at,
            mangadex: None,
        });
    }
    Ok(chapters)
}

/// Detect Madara's single-page pagination dropdown (`select#single-pager`).
pub fn has_single_pager(body: &str) -> bool {
    let document = Html::parse_document(body);
    let selector = Selector::parse("select#single-pager").expect("static CSS selector");
    document.select(&selector).next().is_some()
}

/// Parse ordered chapter page image URLs from a Madara reader page.
pub fn parse_pages(body: &str, base: &Url, config: &SiteConfig) -> Result<Vec<Url>> {
    validate_site_response_for(config.name, body)?;
    let document = Html::parse_document(body);
    let primary = Selector::parse("div.page-break img").expect("static CSS selector");
    let fallback = Selector::parse("div.reading-content img").expect("static CSS selector");

    let mut pages: Vec<Url> = document
        .select(&primary)
        .filter_map(|image| page_link(image, base, config))
        .collect();
    if pages.is_empty() {
        pages = document
            .select(&fallback)
            .filter_map(|image| page_link(image, base, config))
            .collect();
    }

    let mut seen = HashSet::new();
    pages.retain(|url| seen.insert(url.clone()));
    ensure!(!pages.is_empty(), "no static {} pages found", config.name);
    Ok(pages)
}

fn page_link(image: ElementRef<'_>, base: &Url, config: &SiteConfig) -> Option<Url> {
    let raw = ["data-src", "data-lazy-src", "data-cfsrc", "src"]
        .into_iter()
        .filter_map(|attribute| image.value().attr(attribute))
        .map(str::trim)
        .find(|value| !value.is_empty() && !is_placeholder(value))?;
    let url = https_link(base, raw)?;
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

fn cover_link(image: ElementRef<'_>, base: &Url) -> Option<Url> {
    let raw = ["data-src", "data-lazy-src", "data-cfsrc", "src"]
        .into_iter()
        .filter_map(|attribute| image.value().attr(attribute))
        .map(str::trim)
        .find(|value| !value.is_empty() && !is_placeholder(value))?;
    https_link(base, raw)
}

fn is_placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("data:") || lower.ends_with("/dflazy.jpg")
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

    const TEST_HTML_CONFIG: SiteConfig = SiteConfig {
        name: "TestMadara",
        host: "madara.example",
        series_prefix: "/manga/",
        chapter_mode: ChapterMode::Html,
        image_hosts: &["cdn.madara.example"],
        image_host_suffixes: &[],
    };

    struct TestAjaxV2Site;
    impl MadaraSite for TestAjaxV2Site {
        const CONFIG: SiteConfig = SiteConfig {
            chapter_mode: ChapterMode::AjaxV2,
            ..TEST_HTML_CONFIG
        };
    }
    type TestAjaxV2 = Madara<TestAjaxV2Site>;

    #[test]
    fn madara_search_extracts_series_and_lazy_covers() -> Result<()> {
        let base = Url::parse("https://madara.example/?s=lantern&post_type=wp-manga")?;
        let hits = parse_search_results(
            include_str!("../fixtures/madara/search.html"),
            &base,
            &TEST_HTML_CONFIG,
            10,
        )?;
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Lantern & Guild");
        assert_eq!(hits[0].url, "https://madara.example/manga/lantern-guild/");
        assert_eq!(
            hits[0].cover_url.as_deref(),
            Some("https://madara.example/wp-content/uploads/2026/01/lantern.jpg")
        );
        assert_eq!(hits[1].title, "Harbor Chronicles");
        assert_eq!(
            hits[1].cover_url.as_deref(),
            Some("https://cdn.madara.example/posters/harbor.webp")
        );
        Ok(())
    }

    #[test]
    fn madara_html_chapters_filter_series_and_keep_dates_and_post_id() -> Result<()> {
        let series_url = Url::parse("https://madara.example/manga/lantern-guild/")?;
        let html = include_str!("../fixtures/madara/series-html.html");
        assert_eq!(extract_post_id(html).as_deref(), Some("9012"));
        let chapters = parse_chapters(html, &series_url, "lantern-guild", &TEST_HTML_CONFIG)?;
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].id, "chapter-12");
        assert_eq!(chapters[0].title, "Chapter 12 - Finale");
        assert_eq!(
            chapters[0].url.as_str(),
            "https://madara.example/manga/lantern-guild/chapter-12/"
        );
        assert_eq!(
            chapters[0].published_at.as_deref(),
            Some("December 16, 2026")
        );
        assert_eq!(chapters[1].id, "volume-1/chapter-11");
        assert_eq!(chapters[1].published_at.as_deref(), Some("2 hours ago"));
        Ok(())
    }

    #[tokio::test]
    async fn madara_ajax_v2_posts_to_series_ajax_chapters_endpoint() -> Result<()> {
        let series_url = Url::parse("https://madara.example/manga/lantern-guild/")?;
        let chapters = TestAjaxV2::chapters(
            &Client::new(),
            &series_url,
            "lantern-guild",
            None,
            |request| async {
                let req = request.build()?;
                assert_eq!(req.method(), reqwest::Method::POST);
                assert_eq!(
                    req.url().as_str(),
                    "https://madara.example/manga/lantern-guild/ajax/chapters/"
                );
                assert_eq!(req.headers()[header::REFERER], series_url.as_str());
                assert_eq!(req.headers()["x-requested-with"], "XMLHttpRequest");
                Ok(include_str!("../fixtures/madara/chapters-ajax.html").to_owned())
            },
        )
        .await?;
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].id, "chapter-20");
        assert_eq!(chapters[0].title, "Chapter 20 - END");
        assert_eq!(chapters[0].published_at.as_deref(), Some("January 3, 2026"));
        assert_eq!(chapters[1].id, "chapter-19");
        assert_eq!(chapters[1].published_at, None);
        Ok(())
    }

    #[test]
    fn madara_pages_trim_lazy_attrs_validate_hosts_and_detect_single_pager() -> Result<()> {
        let chapter_url = Url::parse("https://madara.example/manga/lantern-guild/chapter-20/")?;
        let pages = parse_pages(
            include_str!("../fixtures/madara/chapter-pages.html"),
            &chapter_url,
            &TEST_HTML_CONFIG,
        )?;
        assert_eq!(
            pages.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://cdn.madara.example/manga_1/ch20/01.jpg",
                "https://madara.example/wp-content/uploads/WP-manga/data/02.webp",
                "https://madara.example/wp-content/uploads/03.jpg",
            ]
        );
        assert!(!has_single_pager(include_str!(
            "../fixtures/madara/chapter-pages.html"
        )));
        assert!(has_single_pager(include_str!(
            "../fixtures/madara/chapter-single-pager.html"
        )));
        Ok(())
    }

    #[test]
    fn madara_stops_on_challenges_and_validates_routes() -> Result<()> {
        let base = Url::parse("https://madara.example/manga/lantern-guild/")?;
        let challenge = "<title>Just a moment</title>";
        assert!(parse_search_results(challenge, &base, &TEST_HTML_CONFIG, 5).is_err());
        assert!(parse_chapters(challenge, &base, "lantern-guild", &TEST_HTML_CONFIG).is_err());
        assert!(parse_pages(challenge, &base, &TEST_HTML_CONFIG).is_err());

        assert_eq!(
            LHTranslation::series_id(&Url::parse("https://lhtranslation.net/manga/sample/")?)
                .as_deref(),
            Some("sample")
        );
        assert_eq!(
            LHTranslation::chapter_id(&Url::parse(
                "https://lhtranslation.net/manga/sample/chapter-20/"
            )?)
            .as_deref(),
            Some("chapter-20")
        );
        assert!(LHTranslation::chapter_id(&Url::parse(
            "https://lhtranslation.net/manga/sample/ajax/chapters/"
        )?)
        .is_none());
        assert!(ManhuaHot::series_id(&Url::parse("http://manhuahot.com/manga/sample/")?).is_none());
        assert!(ManhuaHot::chapter_id(&Url::parse(
            "https://manhuahot.com.example/manga/sample/chap-1/"
        )?)
        .is_none());
        Ok(())
    }
}
