//! Flame Comics publishes catalogs, chapters and page manifests as Next.js data.
//! Only fixed HTTPS routes and the site's image CDN are used.
use crate::{
    chapters::RemoteChapter,
    connector,
    search::{SearchHit, SearchMode},
};
use anyhow::{bail, ensure, Context, Result};
use reqwest::{header, Client, RequestBuilder, Url};
use scraper::{Html, Selector};
use serde_json::Value;
use std::collections::HashSet;
use std::future::Future;

pub struct FlameComics;

impl crate::provider::Source for FlameComics {
    fn series_id(url: &Url) -> Option<String> {
        series_id(url)
    }

    fn chapter_id(url: &Url) -> Option<String> {
        chapter_id(url)
    }

    async fn search(
        client: &Client,
        query: &str,
        limit: usize,
        _mode: SearchMode,
    ) -> Result<Vec<SearchHit>> {
        search(client, query, limit).await
    }

    async fn chapters<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        _id: &str,
        _language: Option<&str>,
        _read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<RemoteChapter>> {
        list_chapters(client, url).await
    }

    async fn pages<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        _id: &str,
        _read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>> {
        page_urls(client, url).await
    }
}

const HOME: &str = "https://flamecomics.xyz/";
const CDN: &str = "https://cdn.flamecomics.xyz/uploads/images/series/";
const MAX_HTML: usize = 8 * 1024 * 1024;

fn site(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("flamecomics.xyz")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

fn valid_token(token: &str) -> bool {
    token.len() == 16 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

fn route(url: &Url) -> Option<(&str, Option<&str>)> {
    if !site(url) {
        return None;
    }
    let path = url.path().strip_prefix("/series/")?;
    let path = path.strip_suffix('/').unwrap_or(path);
    let (id, token) = match path.split_once('/') {
        Some((id, t)) if valid_token(t) => (id, Some(t)),
        Some(_) => return None,
        None => (path, None),
    };
    (id.bytes().all(|b| b.is_ascii_digit()) && !id.starts_with('0') && id.parse::<u64>().is_ok())
        .then_some((id, token))
}

pub fn series_id(url: &Url) -> Option<String> {
    let (id, t) = route(url)?;
    t.is_none().then(|| id.to_owned())
}

pub fn chapter_id(url: &Url) -> Option<String> {
    Some(route(url)?.1?.to_owned())
}

async fn fetch(client: &Client, path: &str) -> Result<Value> {
    let url = Url::parse(HOME)?.join(path)?;
    ensure!(site(&url), "invalid Flame Comics route");
    let mut response = client
        .get(url.clone())
        .header(header::REFERER, HOME)
        .send()
        .await?;
    ensure!(response.url() == &url, "unexpected Flame Comics redirect");
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len().saturating_add(chunk.len()) <= MAX_HTML,
            "Flame Comics response too large"
        );
        bytes.extend_from_slice(&chunk);
    }
    let html = std::str::from_utf8(&bytes)?;
    check_challenge(html)?;
    response.error_for_status()?;
    props(html)
}

fn check_challenge(html: &str) -> Result<()> {
    let lower = html.to_ascii_lowercase();
    if [
        "cf-chl-",
        "__cf_chl_",
        "<title>just a moment",
        "verify you are human",
        "checking your browser",
        "cf-turnstile",
    ]
    .iter()
    .any(|s| lower.contains(s))
    {
        bail!("Flame Comics requested browser verification. Request stopped");
    }
    Ok(())
}

fn props(html: &str) -> Result<Value> {
    let doc = Html::parse_document(html);
    let selector = Selector::parse("script#__NEXT_DATA__").expect("static selector");
    let script = doc
        .select(&selector)
        .next()
        .context("Flame Comics page data missing")?;
    let mut data: Value =
        serde_json::from_str(&script.inner_html()).context("invalid Flame Comics data")?;
    let props = data
        .pointer_mut("/props/pageProps")
        .context("missing Flame Comics page properties")?
        .take();
    ensure!(props.is_object(), "invalid Flame Comics page properties");
    Ok(props)
}

fn image(dir: &str, name: &str, version: Option<u64>) -> Result<Url> {
    ensure!(
        !name.is_empty()
            && !name.contains(['/', '\\', '%', '?', '#'])
            && !name.chars().any(char::is_control),
        "invalid Flame Comics image name"
    );
    let mut url = Url::parse(CDN)?.join(dir)?;
    url.path_segments_mut()
        .expect("CDN is hierarchical")
        .pop_if_empty()
        .push(name);
    ensure!(
        connector::image_extension(&url).is_some(),
        "unsupported Flame Comics image"
    );
    if let Some(v) = version {
        url.set_query(Some(&v.to_string()));
    }
    Ok(url)
}

pub async fn search(client: &Client, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
    let query = query.trim();
    ensure!(
        !query.is_empty() && query.len() <= 200,
        "invalid Flame Comics query"
    );
    let home = crate::provider::Provider::FlameComics.matches_homepage_query(query);
    let data = fetch(client, if home { "/" } else { "/browse" }).await?;
    catalog(&data, if home { None } else { Some(query) }, limit)
}

fn catalog(data: &Value, query: Option<&str>, limit: usize) -> Result<Vec<SearchHit>> {
    let mut entries = Vec::new();
    if query.is_some() {
        entries.extend(
            data["series"]
                .as_array()
                .context("Flame Comics catalog missing")?,
        );
    } else {
        for section in ["latestEntries", "popularEntries", "staffPicks"] {
            for block in data[section]["blocks"].as_array().into_iter().flatten() {
                entries.extend(block["series"].as_array().into_iter().flatten());
            }
        }
    }
    ensure!(!entries.is_empty(), "Flame Comics catalog is empty");
    let needle = query.unwrap_or_default().to_lowercase();
    let mut seen = HashSet::new();
    Ok(entries
        .into_iter()
        .filter_map(|row: &Value| {
            let id = row["series_id"].as_u64()?;
            let title = row["title"].as_str()?.trim();
            if id == 0
                || title.is_empty()
                || row["type"]
                    .as_str()
                    .is_some_and(|kind| kind.to_ascii_lowercase().contains("novel"))
                || !title.to_lowercase().contains(&needle)
                || !seen.insert(id)
            {
                return None;
            }
            let cover_url = row["cover"]
                .as_str()
                .and_then(|file| image(&format!("{id}/"), file, row["last_edit"].as_u64()).ok())
                .map(Into::into);
            Some(SearchHit {
                title: title.to_owned(),
                url: format!("{HOME}series/{id}"),
                cover_url,
            })
        })
        .take(limit)
        .collect())
}

pub async fn list_chapters(client: &Client, url: &Url) -> Result<Vec<RemoteChapter>> {
    let id = series_id(url).context("invalid Flame Comics series URL")?;
    let data = fetch(client, &format!("series/{id}")).await?;
    chapters(&data, id.parse()?)
}

fn unavailable(row: &Value) -> bool {
    ["draft", "hidden", "notice", "locked"]
        .iter()
        .any(|k| !matches!(&row[k], Value::Null | Value::Bool(false)) && row[k].as_u64() != Some(0))
}

fn chapters(data: &Value, id: u64) -> Result<Vec<RemoteChapter>> {
    ensure!(
        data["series"]["series_id"].as_u64() == Some(id),
        "Flame Comics returned a different series"
    );
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for row in data["chapters"]
        .as_array()
        .context("missing Flame Comics chapters")?
    {
        if unavailable(row) {
            continue;
        }
        ensure!(
            row["series_id"].as_u64() == Some(id),
            "mismatched Flame Comics series"
        );
        let token = row["token"]
            .as_str()
            .filter(|t| valid_token(t))
            .context("invalid Flame Comics chapter token")?;
        if !seen.insert(token) {
            continue;
        }
        let number = row["chapter"].as_str().unwrap_or_default().trim();
        let number = if number.contains('.') {
            number.trim_end_matches('0').trim_end_matches('.')
        } else {
            number
        };
        let title = row["title"].as_str().unwrap_or_default().trim();
        let title = match (number, title) {
            ("", "") => "Oneshot".to_owned(),
            ("", t) => t.to_owned(),
            (n, "") => format!("Chapter {n}"),
            (n, t) => format!("Chapter {n} · {t}"),
        };
        let published_at = row["release_date"]
            .as_i64()
            .and_then(|v| chrono::DateTime::from_timestamp(v, 0))
            .map(|d| d.to_rfc3339());
        out.push(RemoteChapter {
            id: token.to_owned(),
            title,
            url: Url::parse(&format!("{HOME}series/{id}/{token}"))?,
            published_at,
            mangadex: None,
        });
    }
    Ok(out)
}

pub async fn page_urls(client: &Client, url: &Url) -> Result<Vec<Url>> {
    let (id, Some(token)) = route(url).context("invalid Flame Comics URL")? else {
        bail!("expected a Flame Comics chapter")
    };
    let data = fetch(client, &format!("series/{id}/{token}")).await?;
    pages(&data, id.parse()?, token)
}

fn pages(data: &Value, id: u64, token: &str) -> Result<Vec<Url>> {
    let row = &data["chapter"];
    ensure!(
        row["series_id"].as_u64() == Some(id)
            && row["token"].as_str() == Some(token)
            && valid_token(token),
        "Flame Comics returned a different chapter"
    );
    ensure!(!unavailable(row), "Flame Comics chapter is unavailable");
    let images = row["images"]
        .as_object()
        .context("missing Flame Comics page list")?;
    ensure!(!images.is_empty(), "Flame Comics chapter has no pages");
    let dir = format!("{id}/{token}/");
    // The manifest is keyed by zero-based page number. Source order and
    // lexicographic sorting both break on chapters with more than ten pages.
    (0..images.len())
        .map(|i| {
            let file = images
                .get(&i.to_string())
                .and_then(|v| v["name"].as_str())
                .context("incomplete Flame Comics page list")?;
            image(&dir, file, row["edit_time"].as_u64())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Provider;
    use serde_json::json;

    const TOKEN: &str = "abcdef0123456789";

    #[test]
    fn only_accepts_distinct_https_series_and_chapter_routes() {
        let series = Url::parse("https://flamecomics.xyz/series/42").unwrap();
        let chapter = Url::parse(&format!("{series}/{TOKEN}")).unwrap();
        assert_eq!(
            Provider::from_series_url(series.as_str()),
            Some(Provider::FlameComics)
        );
        assert_eq!(Provider::from_series_url(chapter.as_str()), None);
        assert_eq!(chapter_id(&chapter).as_deref(), Some(TOKEN));
        assert_eq!(chapter_id(&series), None);
        for raw in [
            "http://flamecomics.xyz/series/42",
            "https://flamecomics.xyz.example/series/42",
            "https://user@flamecomics.xyz/series/42",
            "https://flamecomics.xyz:444/series/42",
            "https://flamecomics.xyz/novel/42",
            "https://flamecomics.xyz/series/42/invalid",
            "https://flamecomics.xyz/series/42/abcdef0123456789/more",
        ] {
            let url = Url::parse(raw).unwrap();
            assert!(route(&url).is_none(), "{url}");
        }
    }

    #[test]
    fn stops_at_verification_and_recognizes_only_homepage() {
        assert!(check_challenge("<title>Just a moment...</title>").is_err());
        assert!(check_challenge("Verify you are human").is_err());
        assert!(check_challenge("<title>Flame Comics</title>").is_ok());
        assert!(crate::provider::Provider::FlameComics.matches_homepage_query(HOME));
        assert!(crate::provider::Provider::FlameComics
            .matches_homepage_query("https://flamecomics.xyz"));
        assert!(!crate::provider::Provider::FlameComics
            .matches_homepage_query("https://flamecomics.xyz/genre/official"));
        assert!(!crate::provider::Provider::FlameComics
            .matches_homepage_query("https://flamecomics.xyz.example/"));
    }

    #[test]
    fn homepage_combines_sections_and_search_skips_novels() {
        let a = json!({"series_id":1,"title":"First","cover":"cover.webp","last_edit":123});
        let b = json!({"series_id":2,"title":"Second"});
        let novel = json!({"novel_id":2,"title":"Second novel"});
        let home = json!({"latestEntries":{"blocks":[{"series":[a,novel]}]},"popularEntries":{"blocks":[{"series":[a,b]}]}});
        let html = format!(
            r#"<script id="__NEXT_DATA__" type="application/json">{{"props":{{"pageProps":{home}}}}}</script>"#
        );
        let hits = catalog(&props(&html).unwrap(), None, 32).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0].cover_url.as_deref(),
            Some("https://cdn.flamecomics.xyz/uploads/images/series/1/cover.webp?123")
        );
        assert_eq!(hits[1].url, "https://flamecomics.xyz/series/2");
        let all =
            json!({"series":[a,novel,b,{"series_id":3,"title":"Second novel","type":"Novel"}]});
        assert_eq!(catalog(&all, Some("e"), 1).unwrap().len(), 1);
        assert_eq!(catalog(&all, Some("SECOND"), 32).unwrap().len(), 1);
        assert!(catalog(&all, Some("absent"), 32).unwrap().is_empty());
        assert!(props("<html>Missing data</html>").is_err());
    }

    #[test]
    fn chapter_markers_and_dates_survive_fractional_numbers_and_notices() {
        let row = json!({"series_id":42,"chapter":"2.50","title":"Example","token":TOKEN,"release_date":123});
        let data = json!({"series":{"series_id":42},"chapters":[{"notice":1},row,row,{"series_id":42,"chapter":"0.00","token":"1234567890abcdef"}]});
        let result = chapters(&data, 42).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].title, "Chapter 2.5 · Example");
        assert_eq!(
            result[0].published_at.as_deref(),
            Some("1970-01-01T00:02:03+00:00")
        );
        assert_eq!(
            result[0].id,
            Provider::FlameComics.chapter_marker(result[0].url.as_str())
        );
        assert_eq!(result[1].title, "Chapter 0");
        assert!(chapters(&data, 41).is_err());
    }

    #[test]
    fn manifest_is_numeric_complete_and_cdn_only() {
        let mut data = json!({"chapter":{"series_id":42,"token":TOKEN,"edit_time":55,"images":{}}});
        for i in 0..12 {
            data["chapter"]["images"][i.to_string()] = json!({"name":format!("part {i}.png")});
        }
        let urls = pages(&data, 42, TOKEN).unwrap();
        assert_eq!(urls[10].as_str(),"https://cdn.flamecomics.xyz/uploads/images/series/42/abcdef0123456789/part%2010.png?55");
        assert!(pages(&data, 41, TOKEN).is_err());
        assert!(pages(&data, 42, "1234567890abcdef").is_err());
        data["chapter"]["hidden"] = json!(1);
        assert!(pages(&data, 42, TOKEN).is_err());
        data["chapter"]["hidden"] = json!(0);
        for name in [
            "../evil.jpg",
            "https://other.example/image.png",
            "%2foutside.jpg",
            "bad.html",
        ] {
            data["chapter"]["images"]["2"]["name"] = json!(name);
            assert!(pages(&data, 42, TOKEN).is_err());
        }
        data["chapter"]["images"]
            .as_object_mut()
            .unwrap()
            .remove("2");
        assert!(pages(&data, 42, TOKEN).is_err());
    }

    #[tokio::test]
    #[ignore = "queries live Flame Comics listings and checks one CDN image"]
    async fn live_flamecomics() -> Result<()> {
        use crate::search::SearchMode;
        let mut builder = Client::builder().timeout(std::time::Duration::from_secs(30));
        // A test runner behind a TLS proxy can supply its own trusted root bundle.
        if let Some(file) = std::env::var_os("RUSTYNEKO_TEST_CA_BUNDLE") {
            for root in reqwest::Certificate::from_pem_bundle(&std::fs::read(file)?)? {
                builder = builder.add_root_certificate(root);
            }
        }
        let client = builder.build()?;
        let provider = Provider::FlameComics;
        let pause = std::time::Duration::from_millis(provider.pacing().request_ms);
        let home = provider
            .search(&client, HOME, 32, SearchMode::Standard)
            .await?;
        ensure!(!home.is_empty(), "homepage missing");
        tokio::time::sleep(pause).await;
        let hits = provider
            .search(&client, "Omniscient Reader", 32, SearchMode::Standard)
            .await?;
        let hit = hits.first().context("no matching titles")?;
        tokio::time::sleep(pause).await;
        let series = provider
            .series(Url::parse(&hit.url)?)
            .context("invalid series")?;
        let rows = series
            .list_chapters(&client, None, crate::chapters::fetch_text)
            .await?;
        let row = rows.first().context("no chapters")?;
        tokio::time::sleep(pause).await;
        let chapter = provider.chapter(&row.url).context("invalid chapter")?;
        let urls = chapter
            .page_urls(&client, crate::chapters::fetch_text)
            .await?;
        tokio::time::sleep(pause).await;
        let response = client
            .get(urls[0].clone())
            .header(header::REFERER, chapter.referer())
            .send()
            .await?
            .error_for_status()?;
        ensure!(response.url() == &urls[0], "unexpected page redirect");
        let bytes = response.bytes().await?;
        let format = image::guess_format(&bytes)?;
        eprintln!(
            "{} homepage hits, {}, {} chapters, {}, {} pages, first page {format:?}, {} bytes",
            home.len(),
            hit.title,
            rows.len(),
            row.title,
            urls.len(),
            bytes.len()
        );
        Ok(())
    }
}
