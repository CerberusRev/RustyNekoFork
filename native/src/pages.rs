//! Resolve a validated chapter URL before starting any filesystem work.
use crate::{
    connector, downloader::DownloadOptions, mangadex, mangadot, mangapill, provider::Provider,
};
use anyhow::{ensure, Result};
use reqwest::{header, Client, RequestBuilder, Url};
use std::{future::Future, time::Duration};

pub struct ChapterRef<'a> {
    provider: Provider,
    url: &'a Url,
    id: String,
}

impl Provider {
    pub fn chapter(self, url: &Url) -> Option<ChapterRef<'_>> {
        Some(ChapterRef {
            provider: self,
            url,
            id: self.chapter_id_from_url(url)?,
        })
    }
}

impl ChapterRef<'_> {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub async fn page_urls<F: Future<Output = Result<String>>>(
        &self,
        client: &Client,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>> {
        let pages = match self.provider {
            Provider::WeebCentral => {
                let mut images = self.url.clone();
                images
                    .path_segments_mut()
                    .map_err(|_| anyhow::anyhow!("invalid chapter URL"))?
                    .pop_if_empty()
                    .push("images");
                images.set_query(Some(
                    "is_prev=False&current_page=1&reading_style=long_strip",
                ));
                let request = client
                    .get(images)
                    .header(header::REFERER, self.url.as_str());
                connector::parse_image_urls(&read_html(request).await?, self.url)?
            }
            Provider::MangaDex => mangadex::chapter_pages(client, &self.id).await?,
            Provider::MangaPill => mangapill::page_urls(client, self.url.as_str()).await?,
            Provider::FlameComics => crate::flamecomics::page_urls(client, self.url).await?,
            Provider::MangaDot => mangadot::page_urls(client, self.url.as_str()).await?,
        };
        ensure!(
            !pages.is_empty(),
            "{} returned no chapter pages",
            self.provider.label()
        );
        Ok(pages)
    }

    pub fn referer(&self) -> &str {
        if self.provider == Provider::MangaDex {
            self.provider.base_url()
        } else {
            self.url.as_str()
        }
    }

    pub fn cli_options(&self) -> DownloadOptions<'_> {
        let delay = match self.provider {
            Provider::WeebCentral => 1_200,
            other => other.default_request_delay_ms(),
        };
        DownloadOptions {
            provider_label: self.provider.label(),
            referer: self.referer(),
            user_agent: (self.provider == Provider::MangaDex)
                .then_some("RustyNeko/0.1 (native manga client)"),
            delay: Duration::from_millis(delay),
            delay_first_page: matches!(
                self.provider,
                Provider::MangaDot | Provider::MangaDex | Provider::FlameComics
            ),
        }
    }

    #[cfg(feature = "gui")]
    pub fn desktop_options(&self, request_ms: u64, mangadex_ms: u64) -> DownloadOptions<'_> {
        let mut options = self.cli_options();
        let delay = match self.provider {
            Provider::WeebCentral => 0,
            Provider::MangaDex => {
                options.referer = "";
                mangadex_ms
            }
            Provider::MangaDot | Provider::MangaPill | Provider::FlameComics => request_ms.max(900),
        };
        options.delay = Duration::from_millis(delay);
        options.delay_first_page = self.provider != Provider::WeebCentral;
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn resolves_weebcentral_pages_in_order_without_a_network_request() {
        let url = Url::parse("https://weebcentral.com/chapters/ABC/?old=1").unwrap();
        let chapter = Provider::WeebCentral.chapter(&url).unwrap();
        let html = r#"<div id="chapter-images">
            <img src="https://cdn.example/1.png">
            <img src="https://cdn.example/1.png">
            <img data-src="https://cdn.example/2.jpg"></div>"#;
        let pages = chapter
            .page_urls(&Client::new(), |request| async {
                let req = request.build()?;
                assert_eq!(req.url().path(), "/chapters/ABC/images");
                assert_eq!(
                    req.url().query(),
                    Some("is_prev=False&current_page=1&reading_style=long_strip")
                );
                assert_eq!(req.headers()[header::REFERER], url.as_str());
                Ok(html.into())
            })
            .await
            .unwrap();
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].path(), "/1.png");
        assert_eq!(pages[1].path(), "/2.jpg");
        assert!(chapter
            .page_urls(&Client::new(), |_| async {
                Ok("<title>Just a moment</title>".into())
            })
            .await
            .is_err());
    }

    #[test]
    fn provider_options_preserve_delays_and_referers() {
        for (provider, path, delay, first, desktop_ms) in [
            (Provider::WeebCentral, "chapters/ABC", 1200, false, 0),
            (
                Provider::MangaDex,
                "chapter/801513ba-a712-498c-8f57-cae55b38cc92",
                1600,
                true,
                500,
            ),
            (
                Provider::MangaPill,
                "chapters/2-2000/test",
                1200,
                false,
                900,
            ),
            (
                Provider::MangaDot,
                "chapter/42?source=official",
                1200,
                true,
                900,
            ),
        ] {
            let url = Url::parse(provider.base_url()).unwrap().join(path).unwrap();
            let chapter = provider.chapter(&url).unwrap();
            let cli = chapter.cli_options();
            assert_eq!(cli.delay, Duration::from_millis(delay));
            assert_eq!(cli.delay_first_page, first);
            assert_eq!(cli.user_agent.is_some(), provider == Provider::MangaDex);
            assert_eq!(
                cli.referer,
                if provider == Provider::MangaDex {
                    provider.base_url()
                } else {
                    url.as_str()
                }
            );
            #[cfg(feature = "gui")]
            {
                let desktop = chapter.desktop_options(100, 500);
                assert_eq!(desktop.delay.as_millis(), desktop_ms as u128);
                assert_eq!(desktop.delay_first_page, provider != Provider::WeebCentral);
                assert_eq!(desktop.referer.is_empty(), provider == Provider::MangaDex);
            }
            #[cfg(not(feature = "gui"))]
            let _ = desktop_ms;
            let mut insecure = url.clone();
            insecure.set_scheme("http").unwrap();
            assert!(provider.chapter(&insecure).is_none());
        }
    }
}
