//! Shared, side-effect-free WeebCentral parsing.
//!
//! Network requests, user-agent selection and pacing remain with each caller;
//! all three frontends use these parsers so site selectors and anti-challenge
//! handling cannot drift independently.

use crate::{
    chapters::RemoteChapter,
    search::{SearchHit, SearchMode},
};
use anyhow::{bail, ensure, Result};
use reqwest::{header, Client, RequestBuilder, Url};
use scraper::{Html, Selector};
use std::collections::HashSet;
use std::future::Future;
use std::sync::OnceLock;

pub struct WeebCentral;

impl crate::provider::Source for WeebCentral {
    fn series_id(url: &Url) -> Option<String> {
        (url.host_str() == Some(SITE_HOST)).then_some(())?;
        series_id_from_url(url)
    }

    fn chapter_id(url: &Url) -> Option<String> {
        (url.host_str() == Some(SITE_HOST)).then_some(())?;
        chapter_id_from_url(url)
    }

    async fn search(
        client: &Client,
        query: &str,
        limit: usize,
        mode: SearchMode,
    ) -> Result<Vec<SearchHit>> {
        let url = weebcentral_url(query, limit)?;
        let request = client
            .get(url.clone())
            .header("hx-request", "true")
            .header("hx-current-url", "https://weebcentral.com/search");
        let response = match mode {
            SearchMode::Standard => request
                .header(header::REFERER, "https://weebcentral.com/")
                .send()
                .await?
                .error_for_status()?,
            #[cfg(feature = "gui")]
            SearchMode::Interactive { send_error, check } => {
                let response = request
                    .header(header::REFERER, "https://weebcentral.com/search")
                    .send()
                    .await
                    .map_err(|e| anyhow::Error::msg(send_error(e)))?;
                check(response).map_err(anyhow::Error::msg)?
            }
        };
        weebcentral_hits(&response.text().await?, &url, limit)
    }

    async fn chapters<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        id: &str,
        _language: Option<&str>,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<RemoteChapter>> {
        let list = url.join(&format!("/series/{id}/full-chapter-list"))?;
        let request = client
            .get(list.clone())
            .header(header::REFERER, url.as_str())
            .header("hx-request", "true")
            .header("hx-current-url", url.as_str());
        let body = read_html(request).await?;
        Ok(parse_chapters(&body, &list)?
            .into_iter()
            .map(Into::into)
            .collect())
    }

    async fn pages<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        _id: &str,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>> {
        let mut images = url.clone();
        images
            .path_segments_mut()
            .map_err(|_| anyhow::anyhow!("invalid chapter URL"))?
            .pop_if_empty()
            .push("images");
        images.set_query(Some(
            "is_prev=False&current_page=1&reading_style=long_strip",
        ));
        let request = client.get(images).header(header::REFERER, url.as_str());
        parse_image_urls(&read_html(request).await?, url)
    }
}

pub fn weebcentral_url(query: &str, limit: usize) -> Result<Url> {
    Ok(Url::parse_with_params(
        "https://weebcentral.com/search/data",
        &[
            ("text", query),
            ("sort", "Best Match"),
            ("order", "Ascending"),
            ("official", "Any"),
            ("display_mode", "Full Display"),
            ("limit", &limit.to_string()),
            ("offset", "0"),
        ],
    )?)
}

pub(crate) fn weebcentral_hits(body: &str, url: &Url, limit: usize) -> Result<Vec<SearchHit>> {
    let mut hits = parse_search_results(body, url)?;
    hits.truncate(limit);
    Ok(hits)
}

fn cached_selector(slot: &'static OnceLock<Selector>, pattern: &str) -> &'static Selector {
    slot.get_or_init(|| Selector::parse(pattern).expect("static CSS selector"))
}

const SITE_HOST: &str = "weebcentral.com";

#[derive(Clone, Debug)]
pub struct Chapter {
    pub id: String,
    pub title: String,
    pub url: Url,
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub published_at: Option<String>,
}

/// Stop parsing when WeebCentral or its edge provider returns an interstitial.
pub fn validate_site_response(body: &str) -> Result<()> {
    validate_site_response_for("WeebCentral", body)
}

/// Stop parsing when a manga site or its edge provider returns a browser
/// verification / anti-bot interstitial.
pub fn validate_site_response_for(site: &str, body: &str) -> Result<()> {
    let lower = body.to_ascii_lowercase();
    if lower.contains("cf-chl-")
        || lower.contains("__cf_chl_")
        || lower.contains("cf-turnstile")
        || (lower.contains("/challenge-platform/") && lower.contains("/orchestrate/"))
        || lower.contains("verify you are human")
        || lower.contains("<title>just a moment")
        || lower.contains("checking your browser")
        || lower.contains("ddos-guard")
    {
        bail!("{site} returned a browser verification page; request stopped");
    }
    Ok(())
}

pub fn series_id_from_url(url: &Url) -> Option<String> {
    resource_id_from_url(url, "series")
}

pub fn chapter_id_from_url(url: &Url) -> Option<String> {
    resource_id_from_url(url, "chapters")
}

fn resource_id_from_url(url: &Url, resource: &str) -> Option<String> {
    if url.scheme() != "https" || url.host_str() != Some(SITE_HOST) {
        return None;
    }
    let mut segments = url.path_segments()?.filter(|segment| !segment.is_empty());
    if segments.next()? != resource {
        return None;
    }
    let id = segments.next()?;
    if id.is_empty()
        || !id
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(id.to_owned())
}

pub fn parse_search_results(body: &str, page_url: &Url) -> Result<Vec<SearchHit>> {
    validate_site_response(body)?;
    let document = Html::parse_document(body);
    static ANCHORS: OnceLock<Selector> = OnceLock::new();
    static TITLES: OnceLock<Selector> = OnceLock::new();
    static IMAGES: OnceLock<Selector> = OnceLock::new();
    let anchors = cached_selector(&ANCHORS, "a[href*='/series/']");
    let titles = cached_selector(&TITLES, ".text-ellipsis");
    let images = cached_selector(&IMAGES, "img");
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for anchor in document.select(anchors) {
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let Ok(url) = page_url.join(href) else {
            continue;
        };
        let Some(id) = series_id_from_url(&url) else {
            continue;
        };
        if !seen.insert(id) {
            continue;
        }

        let title = anchor
            .select(titles)
            .next()
            .map(|node| node.text().collect::<String>().trim().to_owned())
            .filter(|value| !value.is_empty())
            .or_else(|| {
                anchor
                    .select(images)
                    .next()
                    .and_then(|image| image.value().attr("alt"))
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
            })
            .or_else(|| {
                anchor
                    .value()
                    .attr("aria-label")
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| anchor.text().collect::<String>().trim().to_owned());
        if title.is_empty() {
            continue;
        }

        let cover_url = anchor
            .select(images)
            .next()
            .and_then(|image| {
                image
                    .value()
                    .attr("src")
                    .or_else(|| image.value().attr("data-src"))
            })
            .and_then(|src| page_url.join(src).ok())
            .filter(|cover| cover.scheme() == "https")
            .map(|cover| cover.to_string());

        results.push(SearchHit {
            title,
            url: url.to_string(),
            cover_url,
        });
    }
    Ok(results)
}

/// Parse manga cards from WeebCentral's homepage for the dashboard's
/// discovery row. Responsive desktop/mobile duplicates are collapsed by ID.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub fn parse_homepage_results(body: &str, page_url: &Url) -> Result<Vec<SearchHit>> {
    validate_site_response(body)?;
    let document = Html::parse_document(body);
    static CARDS: OnceLock<Selector> = OnceLock::new();
    static SERIES_LINKS: OnceLock<Selector> = OnceLock::new();
    static IMAGES: OnceLock<Selector> = OnceLock::new();
    let cards = cached_selector(&CARDS, "article[data-tip]");
    let series_links = cached_selector(&SERIES_LINKS, "a[href*='/series/']");
    let images = cached_selector(&IMAGES, "img");
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for card in document.select(cards) {
        let Some(anchor) = card.select(series_links).next() else {
            continue;
        };
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let Ok(url) = page_url.join(href) else {
            continue;
        };
        let Some(id) = series_id_from_url(&url) else {
            continue;
        };
        if !seen.insert(id) {
            continue;
        }

        let title = card
            .value()
            .attr("data-tip")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .or_else(|| {
                anchor
                    .select(images)
                    .next()
                    .and_then(|image| image.value().attr("alt"))
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(|value| value.strip_suffix(" cover").unwrap_or(value))
            })
            .unwrap_or_default()
            .to_owned();
        if title.is_empty() {
            continue;
        }

        let cover_url = anchor
            .select(images)
            .next()
            .and_then(|image| {
                image
                    .value()
                    .attr("src")
                    .or_else(|| image.value().attr("data-src"))
            })
            .and_then(|src| page_url.join(src).ok())
            .filter(|cover| cover.scheme() == "https")
            .map(|cover| cover.to_string());

        results.push(SearchHit {
            title,
            url: url.to_string(),
            cover_url,
        });
    }
    ensure!(
        !results.is_empty(),
        "WeebCentral returned no manga for the dashboard"
    );
    Ok(results)
}

pub fn parse_chapters(body: &str, list_url: &Url) -> Result<Vec<Chapter>> {
    validate_site_response(body)?;
    let document = Html::parse_document(body);
    static ANCHORS: OnceLock<Selector> = OnceLock::new();
    static TITLES: OnceLock<Selector> = OnceLock::new();
    let anchors = cached_selector(&ANCHORS, "a[href*='/chapters/']");
    let titles = cached_selector(&TITLES, "span.grow span");
    static TIMES: OnceLock<Selector> = OnceLock::new();
    let times = cached_selector(&TIMES, "time[datetime]");
    let mut seen = HashSet::new();
    let mut chapters = Vec::new();

    for anchor in document.select(anchors) {
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let Ok(url) = list_url.join(href) else {
            continue;
        };
        let Some(id) = chapter_id_from_url(&url) else {
            continue;
        };
        if !seen.insert(id.clone()) {
            continue;
        }
        let title = anchor
            .select(titles)
            .next()
            .map(|node| node.text().collect::<String>().trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| anchor.text().collect::<String>().trim().to_owned());
        if !title.is_empty() {
            let published_at = anchor
                .select(times)
                .next()
                .and_then(|time| time.value().attr("datetime"))
                .map(str::to_owned);
            chapters.push(Chapter {
                id,
                title,
                url,
                published_at,
            });
        }
    }
    Ok(chapters)
}

pub fn parse_image_urls(body: &str, chapter_url: &Url) -> Result<Vec<Url>> {
    validate_site_response(body)?;
    let document = Html::parse_document(body);
    static IMAGES: OnceLock<Selector> = OnceLock::new();
    let images = cached_selector(&IMAGES, "#chapter-images img, img[alt^='Page']");
    let mut seen = HashSet::new();
    let mut urls = Vec::new();

    for image in document.select(images) {
        let Some(src) = image
            .value()
            .attr("src")
            .or_else(|| image.value().attr("data-src"))
        else {
            continue;
        };
        if src.starts_with("data:") {
            continue;
        }
        let Ok(url) = chapter_url.join(src) else {
            continue;
        };
        if url.scheme() != "https"
            || url.host_str() == Some(SITE_HOST)
            || image_extension(&url).is_none()
            || !seen.insert(url.to_string())
        {
            continue;
        }
        urls.push(url);
    }
    ensure!(
        !urls.is_empty(),
        "no chapter page images found in WeebCentral response"
    );
    Ok(urls)
}

pub fn image_extension(url: &Url) -> Option<&'static str> {
    match url.path().rsplit('.').next()?.to_ascii_lowercase().as_str() {
        "avif" => Some("avif"),
        "gif" => Some("gif"),
        "jpeg" => Some("jpeg"),
        "jpg" => Some("jpg"),
        "jxl" => Some("jxl"),
        "png" => Some("png"),
        "webp" => Some("webp"),
        _ => None,
    }
}

/// Determine the stored extension from the response bytes first, because CDN
/// URLs can advertise a misleading suffix (for example `.png` for JPEG data).
pub fn image_extension_from_content(
    url: &Url,
    content_type: &str,
    bytes: &[u8],
) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("jpg");
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.starts_with(b"BM") {
        return Some("bmp");
    }
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        return Some("tiff");
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brands = &bytes[8..bytes.len().min(64)];
        if brands
            .windows(4)
            .any(|brand| brand == b"avif" || brand == b"avis")
        {
            return Some("avif");
        }
        if brands.windows(4).any(|brand| brand == b"jxl ") {
            return Some("jxl");
        }
    }
    if bytes.starts_with(&[0xFF, 0x0A]) {
        return Some("jxl");
    }

    let media_type = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match media_type.as_str() {
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/png" => Some("png"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        "image/avif" => Some("avif"),
        "image/jxl" => Some("jxl"),
        "image/bmp" => Some("bmp"),
        "image/tiff" => Some("tiff"),
        _ => image_extension(url),
    }
}

#[cfg(test)]
mod homepage_tests {
    use super::*;

    #[test]
    fn chapter_list_extracts_optional_dates_without_changing_titles() {
        let url = Url::parse("https://weebcentral.com/").unwrap();
        let body = r#"
            <a href="/chapters/01ABC"><span class="grow"><span>Chapter 94.2</span></span>
                <time datetime="2026-12-06T17:34:03.020Z">December 6</time></a>
            <a href="/chapters/01DEF"><span class="grow"><span>Chapter 94.1</span></span></a>
        "#;
        let chapters = parse_chapters(body, &url).unwrap();
        assert_eq!(chapters[0].title, "Chapter 94.2");
        assert_eq!(
            chapters[0].published_at.as_deref(),
            Some("2026-12-06T17:34:03.020Z")
        );
        assert_eq!(chapters[1].published_at, None);
    }

    #[test]
    fn homepage_javascript_detection_is_not_a_browser_challenge() {
        let url = Url::parse("https://weebcentral.com/").unwrap();
        let body = r#"<article data-tip="GALAXIAS"><a href="/series/01ABC/GALAXIAS">GALAXIAS</a></article>
          <script>var u='/cdn-cgi/challenge-platform/scripts/jsd/main.js?ray=example';</script>"#;
        assert_eq!(
            parse_homepage_results(body, &url).unwrap()[0].title,
            "GALAXIAS"
        );
        assert!(parse_homepage_results("<title>Just a moment...</title>", &url).is_err());
        assert!(parse_homepage_results("<title>Empty</title>", &url).is_err());
    }
}
