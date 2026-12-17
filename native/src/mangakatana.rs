//! MangaKatana HTML connector (`https://mangakatana.com/`).
//!
//! Provenance: Selectors follow HaruNeko's `MangaKatana.ts` at pinned revision
//! `835ca75c378c1ffb7230f098c2b65199e51c105b` (see `docs/HARUNEKO.md`).
//! Reader page URLs are extracted statically from the embedded `thzq` array
//! (with `#imgs .wrap_img img` fallback) with zero JavaScript execution, strict
//! HTTPS/host validation, and anti-bot interstitial stops.

use crate::{
    chapters::RemoteChapter,
    connector::validate_site_response_for,
    provider::Source,
    search::{SearchHit, SearchMode},
};
use anyhow::{ensure, Context, Result};
use reqwest::{header, Client, RequestBuilder, Url};
use scraper::{ElementRef, Html, Selector};
use std::{collections::HashSet, future::Future};

const SITE_HOST: &str = "mangakatana.com";
const SITE_HOME: &str = "https://mangakatana.com/";
const MAX_HTML_BYTES: usize = 8 * 1024 * 1024;

pub struct MangaKatana;

impl Source for MangaKatana {
    fn series_id(url: &Url) -> Option<String> {
        series_id_from_url(url)
    }

    fn chapter_id(url: &Url) -> Option<String> {
        chapter_id_from_url(url)
    }

    async fn search(
        client: &Client,
        query: &str,
        limit: usize,
        _mode: SearchMode,
    ) -> Result<Vec<SearchHit>> {
        let query = query.trim();
        ensure!(!query.is_empty(), "MangaKatana search query is empty");
        ensure!(query.len() <= 200, "MangaKatana search query is too long");
        if limit == 0 {
            return Ok(Vec::new());
        }
        let url =
            Url::parse_with_params(SITE_HOME, &[("search", query), ("search_by", "book_name")])?;
        let (body, final_url) = fetch_site_html(client, url, SITE_HOME).await?;
        parse_search_or_redirect(&body, &final_url, limit)
    }

    async fn chapters<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        id: &str,
        _language: Option<&str>,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<RemoteChapter>> {
        ensure!(
            series_id_from_url(url).as_deref() == Some(id),
            "invalid MangaKatana series URL"
        );
        let request = client.get(url.clone()).header(header::REFERER, SITE_HOME);
        let body = read_html(request).await?;
        parse_chapters(&body, url, id)
    }

    async fn pages<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        _id: &str,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>> {
        ensure!(
            chapter_id_from_url(url).is_some(),
            "invalid MangaKatana chapter URL"
        );
        let request = client.get(url.clone()).header(header::REFERER, SITE_HOME);
        let body = read_html(request).await?;
        parse_pages(&body, url)
    }
}

fn is_site_origin(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(SITE_HOST)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= 160
        && segment != "."
        && segment != ".."
        && !segment.contains(['/', '\\', '?', '#'])
        && !segment.chars().any(char::is_control)
}

pub fn series_id_from_url(url: &Url) -> Option<String> {
    if !is_site_origin(url) {
        return None;
    }
    let rest = url.path().strip_prefix("/manga/")?;
    let slug = rest.strip_suffix('/').unwrap_or(rest);
    if !valid_segment(slug) || slug == "page" {
        return None;
    }
    Some(slug.to_owned())
}

fn chapter_parts_from_url(url: &Url) -> Option<(&str, String)> {
    if !is_site_origin(url) {
        return None;
    }
    let rest = url.path().strip_prefix("/manga/")?;
    let trimmed = rest.strip_suffix('/').unwrap_or(rest);
    let (series, chapter) = trimmed.split_once('/')?;
    if !valid_segment(series) || !valid_segment(chapter) || series == "page" {
        return None;
    }
    Some((series, chapter.to_owned()))
}

pub fn chapter_id_from_url(url: &Url) -> Option<String> {
    Some(chapter_parts_from_url(url)?.1)
}

async fn fetch_site_html(client: &Client, url: Url, referer: &str) -> Result<(String, Url)> {
    ensure!(is_site_origin(&url), "invalid MangaKatana request URL");
    let mut response = client
        .get(url)
        .header(header::REFERER, referer)
        .send()
        .await
        .map_err(reqwest::Error::without_url)
        .context("request MangaKatana HTML")?;
    let final_url = response.url().clone();
    ensure!(
        is_site_origin(&final_url),
        "unexpected MangaKatana redirect to another host"
    );
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len().saturating_add(chunk.len()) <= MAX_HTML_BYTES,
            "MangaKatana HTML response is too large"
        );
        bytes.extend_from_slice(&chunk);
    }
    let body = String::from_utf8_lossy(&bytes).into_owned();
    validate_site_response_for("MangaKatana", &body)?;
    ensure!(
        response.status().is_success(),
        "MangaKatana returned HTTP {}",
        response.status()
    );
    Ok((body, final_url))
}

/// Parse MangaKatana search results, including exact-match redirects directly
/// onto a `/manga/<slug>` series page.
pub fn parse_search_or_redirect(
    body: &str,
    final_url: &Url,
    limit: usize,
) -> Result<Vec<SearchHit>> {
    validate_site_response_for("MangaKatana", body)?;
    if series_id_from_url(final_url).is_some() {
        return Ok(parse_single_series_hit(body, final_url)
            .into_iter()
            .collect());
    }
    parse_search_results(body, final_url, limit)
}

fn parse_single_series_hit(body: &str, series_url: &Url) -> Option<SearchHit> {
    let document = Html::parse_document(body);
    let heading_sel = Selector::parse("h1.heading").expect("static CSS selector");
    let og_sel = Selector::parse(r#"meta[property="og:title"]"#).expect("static CSS selector");
    let cover_sel = Selector::parse("div.cover img").expect("static CSS selector");

    let title = document
        .select(&heading_sel)
        .next()
        .map(|el| collapse_whitespace(&el.text().collect::<String>()))
        .filter(|t| !t.is_empty())
        .or_else(|| {
            document
                .select(&og_sel)
                .next()
                .and_then(|el| el.value().attr("content"))
                .map(collapse_whitespace)
                .filter(|t| !t.is_empty())
        })?;
    let mut clean_url = series_url.clone();
    clean_url.set_query(None);
    clean_url.set_fragment(None);
    let cover = document
        .select(&cover_sel)
        .next()
        .and_then(|img| cover_link(img, series_url));
    Some(SearchHit::from_urls(title, clean_url, cover))
}

pub fn parse_search_results(body: &str, base: &Url, limit: usize) -> Result<Vec<SearchHit>> {
    validate_site_response_for("MangaKatana", body)?;
    let document = Html::parse_document(body);
    let items = Selector::parse("div#book_list div.item").expect("static CSS selector");
    let title_link = Selector::parse("div.text h3.title a[href]").expect("static CSS selector");
    let img_sel = Selector::parse("div.media img").expect("static CSS selector");
    let mut seen = HashSet::new();
    let mut hits = Vec::new();

    for item in document.select(&items) {
        let Some(anchor) = item.select(&title_link).next() else {
            continue;
        };
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let Some(url) = site_link(base, href) else {
            continue;
        };
        if series_id_from_url(&url).is_none() || !seen.insert(url.clone()) {
            continue;
        }
        let title = collapse_whitespace(&anchor.text().collect::<String>());
        if title.is_empty() {
            continue;
        }
        let cover = item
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

pub fn parse_chapters(
    body: &str,
    base: &Url,
    expected_series_id: &str,
) -> Result<Vec<RemoteChapter>> {
    validate_site_response_for("MangaKatana", body)?;
    let document = Html::parse_document(body);
    let rows = Selector::parse("div.chapters table tbody tr").expect("static CSS selector");
    let link_sel = Selector::parse("div.chapter a[href]").expect("static CSS selector");
    let date_sel = Selector::parse("div.update_time").expect("static CSS selector");
    let mut seen = HashSet::new();
    let mut chapters = Vec::new();

    for row in document.select(&rows) {
        let Some(anchor) = row.select(&link_sel).next() else {
            continue;
        };
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let Some(url) = site_link(base, href) else {
            continue;
        };
        let Some((series_slug, chapter_id)) = chapter_parts_from_url(&url) else {
            continue;
        };
        if series_slug != expected_series_id || !seen.insert(url.clone()) {
            continue;
        }
        let title = collapse_whitespace(&anchor.text().collect::<String>());
        if title.is_empty() {
            continue;
        }
        let published_at = row
            .select(&date_sel)
            .next()
            .map(|el| collapse_whitespace(&el.text().collect::<String>()))
            .filter(|d| !d.is_empty());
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

/// Extract ordered chapter page URLs from MangaKatana's embedded `thzq` array
/// (or static `#imgs .wrap_img img` fallback) without executing JavaScript.
pub fn parse_pages(body: &str, base: &Url) -> Result<Vec<Url>> {
    validate_site_response_for("MangaKatana", body)?;
    let document = Html::parse_document(body);
    let scripts = Selector::parse("script").expect("static CSS selector");

    let mut pages = Vec::new();
    for script in document.select(&scripts) {
        let text = script.text().collect::<String>();
        let mut extracted: Vec<Url> = extract_named_js_array(&text, "thzq")
            .into_iter()
            .filter_map(|raw| allowed_page_url(base, &raw))
            .collect();
        dedup_urls(&mut extracted);
        if extracted.len() > pages.len() {
            pages = extracted;
        }
    }

    if pages.is_empty() {
        let img_sel = Selector::parse("#imgs .wrap_img img").expect("static CSS selector");
        pages = document
            .select(&img_sel)
            .filter_map(|img| {
                let raw = ["data-src", "data-lazy-src", "src"]
                    .into_iter()
                    .filter_map(|attr| img.value().attr(attr))
                    .map(str::trim)
                    .find(|v| !v.is_empty() && !v.starts_with("data:"))?;
                allowed_page_url(base, raw)
            })
            .collect();
        dedup_urls(&mut pages);
    }

    // Reject chapters that only contain MangaKatana's coming-soon placeholder.
    let real_pages: Vec<Url> = pages
        .into_iter()
        .filter(|url| {
            !url.path()
                .to_ascii_lowercase()
                .ends_with("/coming_soon.jpg")
        })
        .collect();
    ensure!(
        !real_pages.is_empty(),
        "no available MangaKatana pages found"
    );
    Ok(real_pages)
}

/// Statically extract quoted string literals from a JS assignment such as
/// `var thzq = ['https://...', ...];` without evaluating JavaScript.
fn extract_named_js_array(script: &str, var_name: &str) -> Vec<String> {
    let bytes = script.as_bytes();
    let needle = var_name.as_bytes();
    let mut search_from = 0;

    while let Some(rel) = script[search_from..].find(var_name) {
        let start = search_from + rel;
        search_from = start + needle.len();

        let prev_ok =
            start == 0 || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
        if !prev_ok {
            continue;
        }
        let rest = script[start + needle.len()..].trim_start();
        let Some(after_eq) = rest.strip_prefix('=') else {
            continue;
        };
        let after_eq = after_eq.trim_start();
        let Some(after_bracket) = after_eq.strip_prefix('[') else {
            continue;
        };
        let items = parse_js_string_array_body(after_bracket);
        if !items.is_empty() {
            return items;
        }
    }
    Vec::new()
}

fn parse_js_string_array_body(input: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            ']' => break,
            '\'' | '"' => {
                let quote = ch;
                let mut current = String::new();
                while let Some(inner) = chars.next() {
                    if inner == '\\' {
                        if let Some(escaped) = chars.next() {
                            current.push(escaped);
                        }
                    } else if inner == quote {
                        break;
                    } else {
                        current.push(inner);
                    }
                }
                if !current.is_empty() {
                    items.push(current);
                }
            }
            _ => {}
        }
    }
    items
}

fn cover_link(image: ElementRef<'_>, base: &Url) -> Option<Url> {
    let raw = ["data-src", "data-lazy-src", "src"]
        .into_iter()
        .filter_map(|attr| image.value().attr(attr))
        .map(str::trim)
        .find(|v| !v.is_empty() && !v.starts_with("data:"))?;
    https_link(base, raw)
}

fn allowed_page_url(base: &Url, raw: &str) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") {
        return None;
    }
    let url = https_link(base, trimmed)?;
    let host = url.host_str()?;
    let allowed = host == SITE_HOST || host.ends_with(".mangakatana.com");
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

fn site_link(base: &Url, raw: &str) -> Option<Url> {
    let mut url = https_link(base, raw)?;
    url.set_query(None);
    is_site_origin(&url).then_some(url)
}

fn dedup_urls(urls: &mut Vec<Url>) {
    let mut seen = HashSet::new();
    urls.retain(|url| seen.insert(url.clone()));
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mangakatana_parses_search_redirect_chapters_and_thzq_pages() -> Result<()> {
        let search_url = Url::parse("https://mangakatana.com/?search=voyage&search_by=book_name")?;
        let hits = parse_search_or_redirect(
            include_str!("../fixtures/mangakatana/search.html"),
            &search_url,
            10,
        )?;
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Voyage & Archive");
        assert_eq!(
            hits[0].url,
            "https://mangakatana.com/manga/voyage-archive.49"
        );
        assert_eq!(
            hits[0].cover_url.as_deref(),
            Some("https://mangakatana.com/imgs/cover/04e/01/voyage.jpg")
        );
        assert_eq!(hits[1].title, "Compass Tales");
        assert_eq!(
            hits[1].cover_url.as_deref(),
            Some("https://mangakatana.com/imgs/cover/05a/02/compass.jpg")
        );

        // Single-result redirect directly to series page
        let series_url = Url::parse("https://mangakatana.com/manga/voyage-archive.49")?;
        let redirect_hits = parse_search_or_redirect(
            include_str!("../fixtures/mangakatana/series.html"),
            &series_url,
            10,
        )?;
        assert_eq!(redirect_hits.len(), 1);
        assert_eq!(redirect_hits[0].title, "Voyage & Archive");
        assert_eq!(
            redirect_hits[0].cover_url.as_deref(),
            Some("https://mangakatana.com/imgs/cover/04e/01/voyage.jpg")
        );

        let chapters = parse_chapters(
            include_str!("../fixtures/mangakatana/series.html"),
            &series_url,
            "voyage-archive.49",
        )?;
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].id, "c120");
        assert_eq!(chapters[0].title, "Chapter 120: Horizon");
        assert_eq!(
            chapters[0].url.as_str(),
            "https://mangakatana.com/manga/voyage-archive.49/c120"
        );
        assert_eq!(chapters[0].published_at.as_deref(), Some("Dec-05-2026"));
        assert_eq!(chapters[1].id, "c119.5");
        assert_eq!(chapters[1].title, "Chapter 119.5");

        let pages = parse_pages(
            include_str!("../fixtures/mangakatana/chapter.html"),
            &chapters[0].url,
        )?;
        assert_eq!(
            pages.iter().map(Url::as_str).collect::<Vec<_>>(),
            [
                "https://i1.mangakatana.com/token/sample/0.jpg",
                "https://i2.mangakatana.com/token/sample/1.jpg",
                "https://i1.mangakatana.com/token/sample/2.jpg",
            ]
        );
        Ok(())
    }

    #[test]
    fn mangakatana_rejects_challenges_placeholders_and_invalid_routes() -> Result<()> {
        let base = Url::parse("https://mangakatana.com/manga/voyage-archive.49/c1")?;
        let challenge = "<title>Just a moment</title>";
        assert!(parse_search_results(challenge, &base, 5).is_err());
        assert!(parse_chapters(challenge, &base, "voyage-archive.49").is_err());
        assert!(parse_pages(challenge, &base).is_err());
        assert!(parse_pages(
            r#"<script>var thzq=['https://mangakatana.com/imgs/coming_soon.jpg?v=2',];</script>"#,
            &base
        )
        .is_err());

        assert_eq!(
            MangaKatana::series_id(&Url::parse("https://mangakatana.com/manga/one-piece.49")?)
                .as_deref(),
            Some("one-piece.49")
        );
        assert_eq!(
            MangaKatana::chapter_id(&Url::parse(
                "https://mangakatana.com/manga/one-piece.49/c1201"
            )?)
            .as_deref(),
            Some("c1201")
        );
        assert!(
            MangaKatana::series_id(&Url::parse("https://mangakatana.com/manga/page")?).is_none()
        );
        assert!(MangaKatana::chapter_id(&Url::parse(
            "http://mangakatana.com/manga/one-piece.49/c1"
        )?)
        .is_none());
        assert!(MangaKatana::chapter_id(&Url::parse(
            "https://mangakatana.com.example/manga/one-piece.49/c1"
        )?)
        .is_none());
        Ok(())
    }
}
