//! Offline MangaStream HTML prototype. Provenance and scope are in docs/HARUNEKO.md.
use crate::{chapters::RemoteChapter, connector::validate_site_response, search::SearchHit};
use anyhow::{ensure, Result};
use reqwest::Url;
use scraper::{Html, Selector};
use std::collections::HashSet;

fn catalog(body: &str, base: &Url) -> Result<Vec<SearchHit>> {
    validate_site_response(body)?;
    let document = Html::parse_document(body);
    let links = Selector::parse("div#content div.soralist ul li a.series").unwrap();
    let mut seen = HashSet::new();

    Ok(document
        .select(&links)
        .filter_map(|link| {
            let url = site_link(base, link.value().attr("href")?)?;
            let series = url.path().strip_prefix("/manga/")?.strip_suffix('/')?;
            let title = link.text().collect::<String>();
            let title = title.trim();
            if series.is_empty()
                || series.contains('/')
                || title.is_empty()
                || !seen.insert(url.clone())
            {
                return None;
            }
            Some(SearchHit::from_urls(title.to_owned(), url, None))
        })
        .collect())
}

fn chapters(body: &str, base: &Url) -> Result<Vec<RemoteChapter>> {
    validate_site_response(body)?;
    let document = Html::parse_document(body);
    let links = Selector::parse("div#chapterlist ul li div.eph-num a:last-of-type").unwrap();
    let numbers = Selector::parse("span.chapternum").unwrap();
    let mut seen = HashSet::new();

    Ok(document
        .select(&links)
        .filter_map(|link| {
            let url = site_link(base, link.value().attr("href")?)?;
            let slug = url.path().strip_prefix('/')?.strip_suffix('/')?;
            let title = link.select(&numbers).next()?.text().collect::<String>();
            let title = title.trim();
            if slug.is_empty()
                || slug.contains('/')
                || title.is_empty()
                || !seen.insert(url.clone())
            {
                return None;
            }
            Some(RemoteChapter {
                id: url.path().to_owned(),
                title: title.to_owned(),
                url,
                published_at: None,
                mangadex: None,
            })
        })
        .collect())
}

fn pages(body: &str, base: &Url, image_hosts: &[&str]) -> Result<Vec<Url>> {
    validate_site_response(body)?;
    let document = Html::parse_document(body);
    let images = Selector::parse(
        r#"div#readarea img[src]:not([src=""]),
           div#readerarea img[src]:not([src=""]),
           div.reader-area img[src]:not([src=""])"#,
    )
    .unwrap();
    let mut seen = HashSet::new();
    let pages: Vec<_> = document
        .select(&images)
        .filter_map(|image| {
            let raw = ["data-lazy-src", "data-src", "original", "src"]
                .into_iter()
                .filter_map(|attribute| image.value().attr(attribute))
                .map(str::trim)
                .find(|value| !value.is_empty())?;
            let url = https_link(base, raw)?;
            let allowed = url.origin() == base.origin() || image_hosts.contains(&url.host_str()?);
            (allowed && seen.insert(url.clone())).then_some(url)
        })
        .collect();
    ensure!(!pages.is_empty(), "no static MangaStream pages found");
    Ok(pages)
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
    (url.origin() == base.origin()).then_some(url)
}

#[test]
fn mangastream_pipeline_preserves_ids_titles_and_page_order() -> Result<()> {
    let catalog_url = Url::parse("https://comics.example/manga/list-mode/")?;
    let manga = catalog(
        include_str!("../fixtures/mangastream/catalog.html"),
        &catalog_url,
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
    let releases = chapters(
        include_str!("../fixtures/mangastream/series.html"),
        &series_url,
    )?;
    assert_eq!(
        releases
            .iter()
            .map(|chapter| chapter.id.as_str())
            .collect::<Vec<_>>(),
        ["/cobalt-library-chapter-12/", "/cobalt-library-chapter-2/"]
    );
    assert_eq!(releases[0].title, "Chapter 12 – The Door");
    assert!(releases[0].url.query().is_none());
    let images = pages(
        include_str!("../fixtures/mangastream/chapter.html"),
        &releases[0].url,
        &["pages.example"],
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
fn mangastream_stops_at_challenges_and_missing_static_pages() -> Result<()> {
    let base = Url::parse("https://comics.example/chapter/")?;
    let challenge = "<title>Just a moment</title>";
    assert!(catalog(challenge, &base).is_err());
    assert!(chapters(challenge, &base).is_err());
    assert!(pages(challenge, &base, &[]).is_err());
    assert!(pages(
        r#"<script>const images = ['/page.webp'];</script>"#,
        &base,
        &[]
    )
    .is_err());
    Ok(())
}
