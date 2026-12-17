//! An offline source for exercising registration without changing the production catalog.
use crate::{
    chapters::RemoteChapter,
    provider::{Provider, Source},
    search::{SearchHit, SearchMode},
};
use anyhow::{ensure, Result};
use reqwest::{Client, RequestBuilder, Url};
use serde::Deserialize;
use std::future::Future;

const CATALOG: &str = r#"{
    "title": "Sample Manga",
    "series": "https://fixture.example/series/123",
    "cover": "https://fixture.example/cover.webp",
    "chapter": "https://fixture.example/chapters/45",
    "published": "2026-12-17",
    "pages": ["https://fixture.example/1.webp", "https://fixture.example/2.webp"]
}"#;

#[derive(Deserialize)]
struct Catalog {
    title: String,
    series: String,
    cover: String,
    chapter: String,
    published: String,
    pages: Vec<String>,
}

pub struct Fixture;

impl Source for Fixture {
    fn series_id(url: &Url) -> Option<String> {
        path_id(url, "/series/")
    }

    fn chapter_id(url: &Url) -> Option<String> {
        path_id(url, "/chapters/")
    }

    async fn search(_: &Client, query: &str, _: usize, _: SearchMode) -> Result<Vec<SearchHit>> {
        let catalog: Catalog = serde_json::from_str(CATALOG)?;
        if !Provider::Fixture.matches_homepage_query(query)
            && !catalog.title.to_lowercase().contains(&query.to_lowercase())
        {
            return Ok(Vec::new());
        }
        Ok(vec![SearchHit::from_urls(
            catalog.title,
            Url::parse(&catalog.series)?,
            Some(Url::parse(&catalog.cover)?),
        )])
    }

    async fn chapters<F: Future<Output = Result<String>>>(
        _: &Client,
        url: &Url,
        _: &str,
        _: Option<&str>,
        _: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<RemoteChapter>> {
        let catalog: Catalog = serde_json::from_str(CATALOG)?;
        ensure!(url.as_str() == catalog.series, "unknown fixture series");
        let chapter = Url::parse(&catalog.chapter)?;
        Ok(vec![RemoteChapter {
            id: Self::chapter_id(&chapter).unwrap(),
            title: "Chapter 1".into(),
            url: chapter,
            published_at: Some(catalog.published),
            mangadex: None,
        }])
    }

    async fn pages<F: Future<Output = Result<String>>>(
        _: &Client,
        url: &Url,
        _: &str,
        _: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>> {
        let catalog: Catalog = serde_json::from_str(CATALOG)?;
        ensure!(url.as_str() == catalog.chapter, "unknown fixture chapter");
        Ok(catalog
            .pages
            .iter()
            .map(|page| Url::parse(page))
            .collect::<Result<_, _>>()?)
    }
}

fn path_id(url: &Url, prefix: &str) -> Option<String> {
    if url.host_str() != Some("fixture.example") {
        return None;
    }
    let id = url.path().strip_prefix(prefix)?;
    id.parse::<u64>().ok().map(|_| id.to_owned())
}

#[tokio::test]
async fn fixture_uses_the_shared_provider_pipeline() -> Result<()> {
    use clap::ValueEnum;

    let provider = Provider::Fixture;
    assert!(!Provider::value_variants().contains(&provider));
    assert!(!Provider::ALL.contains(&provider));
    assert_eq!(Provider::from_id(provider.id()), None);
    let client = Client::new();
    crate::search(&client, provider, "Sample", 1).await?;
    let hits = provider
        .search(&client, "Sample", 1, SearchMode::Standard)
        .await?;
    assert_eq!(hits.len(), 1);
    let hit = &hits[0];
    assert_eq!(hit.title, "Sample Manga");
    assert!(provider
        .proxy_cover_url(hit.cover_url.as_deref().unwrap())
        .is_some());
    let series = provider.series(Url::parse(&hit.url)?).unwrap();
    assert_eq!(series.id, "123");
    let chapters = series
        .list_chapters(&client, None, |_| async {
            panic!("fixture should not fetch HTML")
        })
        .await?;
    let chapter = &chapters[0];
    assert_eq!(chapter.published_at.as_deref(), Some("2026-12-17"));
    let source = provider.chapter(&chapter.url).unwrap();
    assert_eq!(source.id(), chapter.id);
    let pages = source
        .page_urls(&client, |_| async {
            panic!("fixture should not fetch HTML")
        })
        .await?;
    assert_eq!(
        pages.iter().map(Url::path).collect::<Vec<_>>(),
        ["/1.webp", "/2.webp"]
    );
    assert_eq!(source.cli_options().delay.as_millis(), 1_350);
    #[cfg(feature = "gui")]
    assert_eq!(source.desktop_options(100, 500).delay.as_millis(), 900);
    Ok(())
}
