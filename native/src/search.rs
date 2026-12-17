//! Shared provider search. Callers own pacing, output and bookmark state.
use crate::{connector, mangadex, mangadot, mangapill, provider::Provider};
use anyhow::Result;
use reqwest::{header, Client, Url};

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
    fn from_urls(title: String, url: Url, cover: Option<Url>) -> Self {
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

impl Provider {
    pub async fn search(
        self,
        client: &Client,
        query: &str,
        limit: usize,
        mode: SearchMode,
    ) -> Result<Vec<SearchHit>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        Ok(match self {
            Self::WeebCentral => {
                let url = weebcentral_url(query, limit)?;
                let request = client
                    .get(url.clone())
                    .header("hx-request", "true")
                    .header("hx-current-url", "https://weebcentral.com/search");
                let response = match mode {
                    SearchMode::Standard => request
                        .header(header::REFERER, self.base_url())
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
                weebcentral_hits(&response.text().await?, &url, limit)?
            }
            Self::MangaDex => mangadex::search(client, query, limit)
                .await?
                .into_iter()
                .map(Into::into)
                .collect(),
            Self::MangaPill => mangapill::search(client, query, limit)
                .await?
                .into_iter()
                .map(|m| SearchHit::from_urls(m.title, m.url, m.cover_url))
                .collect(),
            Self::FlameComics => crate::flamecomics::search(client, query, limit).await?,
            Self::MangaDot => mangadot::search(client, query, limit)
                .await?
                .into_iter()
                .map(|m| SearchHit::from_urls(m.title, m.url, m.cover_url))
                .collect(),
        })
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

fn weebcentral_hits(body: &str, url: &Url, limit: usize) -> Result<Vec<SearchHit>> {
    let mut hits = connector::parse_search_results(body, url)?;
    hits.truncate(limit);
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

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
