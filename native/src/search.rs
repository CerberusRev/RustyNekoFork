//! Shared provider search. Callers own pacing, output and bookmark state.
use crate::mangadex;
use reqwest::Url;

#[derive(Clone, Debug, serde::Serialize)]
pub struct SearchHit {
    pub title: String,
    pub url: String,
    pub cover_url: Option<String>,
}

impl From<mangadex::MangaResult> for SearchHit {
    fn from(manga: mangadex::MangaResult) -> Self {
        Self {
            title: manga.title,
            url: format!("https://mangadex.org/title/{}", manga.id),
            cover_url: None,
        }
    }
}

impl SearchHit {
    pub fn from_urls(title: String, url: Url, cover: Option<Url>) -> Self {
        Self {
            title,
            url: url.into(),
            cover_url: cover.map(Into::into),
        }
    }
}

/// The desktop supplies localized network and rate-limit messages.
pub enum SearchMode {
    Standard,
    #[cfg(feature = "gui")]
    Interactive {
        send_error: fn(reqwest::Error) -> String,
        check: fn(reqwest::Response) -> Result<reqwest::Response, String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        connector::{weebcentral_hits, weebcentral_url},
        provider::Provider,
    };
    use reqwest::Client;

    #[tokio::test]
    async fn zero_limit_short_circuits_all_sources() {
        let client = Client::new();
        for provider in Provider::ALL {
            assert!(provider
                .search(&client, "", 0, SearchMode::Standard)
                .await
                .unwrap()
                .is_empty());
        }
    }

    #[test]
    fn weebcentral_keeps_query_and_limits_valid_results() {
        let url = weebcentral_url("A & B+猫", 1).unwrap();
        let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(params["text"], "A & B+猫");
        assert_eq!(params["limit"], "1");
        let hits = weebcentral_hits(
            r#"
            <a href="https://invalid.example/series/1">Invalid</a>
            <a href="/series/ABC/one"><img alt="One" src="/one.png"></a>
            <a href="/series/DEF/two">Two</a>"#,
            &url,
            1,
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "One");
        assert_eq!(hits[0].url, "https://weebcentral.com/series/ABC/one");
        assert_eq!(
            hits[0].cover_url.as_deref(),
            Some("https://weebcentral.com/one.png")
        );
        assert!(weebcentral_hits("<title>Just a moment</title>", &url, 1).is_err());
    }
}
