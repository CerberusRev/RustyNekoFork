//! Chapter listing shared by all frontends. The caller controls request pacing.
use crate::{connector, mangadex, mangadot, mangapill, provider::Provider};
use anyhow::Result;
use reqwest::{header, Client, RequestBuilder, Url};
use std::future::Future;

#[derive(Clone, Debug)]
pub struct RemoteChapter {
    pub id: String,
    pub title: String,
    pub url: Url,
    pub published_at: Option<String>,
    // Keep the full record for scanlation credits, dates and ComicInfo.
    pub mangadex: Option<Box<mangadex::Chapter>>,
}

impl From<connector::Chapter> for RemoteChapter {
    fn from(c: connector::Chapter) -> Self {
        Self {
            id: c.id,
            title: c.title,
            url: c.url,
            published_at: c.published_at,
            mangadex: None,
        }
    }
}

impl From<mangapill::Chapter> for RemoteChapter {
    fn from(c: mangapill::Chapter) -> Self {
        Self {
            id: c.id,
            title: c.title,
            url: c.url,
            published_at: None,
            mangadex: None,
        }
    }
}

impl From<mangadot::Chapter> for RemoteChapter {
    fn from(c: mangadot::Chapter) -> Self {
        Self {
            id: c.id,
            title: c.title,
            url: c.url,
            published_at: c.added_at,
            mangadex: None,
        }
    }
}

impl TryFrom<mangadex::Chapter> for RemoteChapter {
    type Error = anyhow::Error;
    fn try_from(c: mangadex::Chapter) -> Result<Self> {
        Ok(Self {
            url: Url::parse(&format!("https://mangadex.org/chapter/{}", c.id))?,
            id: c.id.clone(),
            title: c.display_title(),
            published_at: c.published_at.clone(),
            mangadex: Some(Box::new(c)),
        })
    }
}

pub fn language(raw: &str) -> Option<&str> {
    let lang = raw.trim();
    (!lang.is_empty() && !lang.eq_ignore_ascii_case("all")).then_some(lang)
}

pub async fn fetch_text(request: RequestBuilder) -> Result<String> {
    Ok(request.send().await?.error_for_status()?.text().await?)
}

/// Ties the validated source and ID to the URL used to fetch the list.
pub struct SeriesRef {
    provider: Provider,
    url: Url,
    pub id: String,
}

impl Provider {
    pub fn series(self, url: Url) -> Option<SeriesRef> {
        Some(SeriesRef {
            provider: self,
            id: self.series_id_from_url(&url)?,
            url,
        })
    }
}

impl SeriesRef {
    pub async fn list_chapters<F: Future<Output = Result<String>>>(
        &self,
        client: &Client,
        translated_language: Option<&str>,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<RemoteChapter>> {
        Ok(match self.provider {
            Provider::WeebCentral => {
                let list = self
                    .url
                    .join(&format!("/series/{}/full-chapter-list", self.id))?;
                let request = client
                    .get(list.clone())
                    .header(header::REFERER, self.url.as_str())
                    .header("hx-request", "true")
                    .header("hx-current-url", self.url.as_str());
                let body = read_html(request).await?;
                connector::parse_chapters(&body, &list)?
                    .into_iter()
                    .map(Into::into)
                    .collect()
            }
            Provider::MangaDex => mangadex::list_chapters(client, &self.id, translated_language)
                .await?
                .into_iter()
                .map(RemoteChapter::try_from)
                .collect::<Result<_>>()?,
            Provider::MangaPill => mangapill::list_chapters(client, self.url.as_str())
                .await?
                .into_iter()
                .map(Into::into)
                .collect(),
            Provider::FlameComics => crate::flamecomics::list_chapters(client, &self.url).await?,
            Provider::MangaDot => mangadot::list_chapters(client, self.url.as_str())
                .await?
                .into_iter()
                .map(Into::into)
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn listing_keeps_order_ids_dates_and_request_headers() {
        let url = Url::parse("https://weebcentral.com/series/XYZ/Test").unwrap();
        assert!(Provider::MangaPill.series(url.clone()).is_none());
        let series = Provider::WeebCentral.series(url.clone()).unwrap();
        const BODY: &str = r#"<a href="/chapters/02"><span class="grow"><span>Chapter 2</span></span><time datetime="2026-01-02">Jan 2</time></a>
            <a href="/chapters/01"><span class="grow"><span>Chapter 1</span></span></a>"#;
        let chapters = series
            .list_chapters(&Client::new(), None, |request| async {
                let req = request.build()?;
                assert_eq!(req.url().path(), "/series/XYZ/full-chapter-list");
                assert_eq!(req.headers()["hx-request"], "true");
                assert_eq!(req.headers()["hx-current-url"], url.as_str());
                assert_eq!(req.headers()[header::REFERER], url.as_str());
                Ok(BODY.to_owned())
            })
            .await
            .unwrap();
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].id, "02");
        assert_eq!(chapters[0].published_at.as_deref(), Some("2026-01-02"));
        assert_eq!(chapters[1].id, "01");
        assert_eq!(chapters[1].published_at, None);
    }

    #[test]
    fn accepts_all_languages_or_trimmed_language() {
        assert_eq!(language(" ALL "), None);
        assert_eq!(language(" "), None);
        assert_eq!(language(" pt-br "), Some("pt-br"));
    }
}
