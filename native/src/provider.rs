//! Stable identifiers and URL validation shared by manga sources.

use clap::ValueEnum;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::fmt;

use crate::{
    chapters::RemoteChapter,
    search::{SearchHit, SearchMode},
};
use anyhow::Result;
use reqwest::{Client, RequestBuilder};
use std::future::Future;

pub const MAX_REQUEST_DELAY_MS: u64 = 60_000;
#[cfg(feature = "gui")]
pub const DEFAULT_MANGADEX_PAGE_MS: u64 = 500;

pub struct Pacing {
    pub request_ms: u64,
    pub headless_min_ms: u64,
    #[cfg(feature = "gui")]
    pub desktop_min_ms: u64,
    pub cli_page_ms: u64,
    pub cli_delay_first_page: bool,
    pub page_referer: PageReferer,
    pub page_user_agent: Option<&'static str>,
    pub headless_image_user_agent: Option<&'static str>,
    #[cfg(feature = "gui")]
    pub desktop_pages: DesktopPages,
    pub fixed_headless_page_delay: bool,
}

pub enum PageReferer {
    Chapter,
    Homepage,
}

#[cfg(feature = "gui")]
pub enum DesktopPages {
    Unpaced,
    AtHome,
    RequestDelay,
}

impl Pacing {
    const fn new(request_ms: u64, minimum_ms: u64) -> Self {
        Self {
            request_ms,
            headless_min_ms: minimum_ms,
            #[cfg(feature = "gui")]
            desktop_min_ms: minimum_ms,
            cli_page_ms: request_ms,
            cli_delay_first_page: true,
            page_referer: PageReferer::Chapter,
            page_user_agent: None,
            headless_image_user_agent: None,
            #[cfg(feature = "gui")]
            desktop_pages: DesktopPages::RequestDelay,
            fixed_headless_page_delay: false,
        }
    }
}

enum CoverPolicy {
    Hidden,
    Remote {
        proxy_hosts: &'static [&'static str],
        proxy_path_prefix: Option<&'static str>,
    },
}

impl CoverPolicy {
    const fn hosts(proxy_hosts: &'static [&'static str]) -> Self {
        Self::Remote {
            proxy_hosts,
            proxy_path_prefix: None,
        }
    }

    fn search_url(&self, raw: &str) -> Option<Url> {
        match self {
            Self::Hidden => None,
            Self::Remote { .. } => https_cover_url(raw),
        }
    }

    fn proxy_url(&self, raw: &str) -> Option<Url> {
        let Self::Remote {
            proxy_hosts,
            proxy_path_prefix,
        } = self
        else {
            return None;
        };
        let url = https_cover_url(raw)?;
        let allowed = proxy_hosts.contains(&url.host_str()?)
            && proxy_path_prefix
                .is_none_or(|prefix| url.port().is_none() && url.path().starts_with(prefix));
        allowed.then_some(url)
    }
}

pub fn https_cover_url(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub trait Source {
    fn series_id(url: &Url) -> Option<String>;
    fn chapter_id(url: &Url) -> Option<String>;
    async fn search(
        client: &Client,
        query: &str,
        limit: usize,
        mode: SearchMode,
    ) -> Result<Vec<SearchHit>>;
    async fn chapters<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        id: &str,
        language: Option<&str>,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<RemoteChapter>>;
    async fn pages<F: Future<Output = Result<String>>>(
        client: &Client,
        url: &Url,
        id: &str,
        read_html: impl FnOnce(RequestBuilder) -> F,
    ) -> Result<Vec<Url>>;
}

// Stable IDs and field names are part of the saved profiles and headless API.
// Attributes in square brackets apply only to the public source list.
macro_rules! providers {
    ($(
        $(#[$enabled:meta])* [$(#[$public:meta])*]
        $(#[$variant_attr:meta])* $variant:ident => {
            id: $id:literal, alias: $alias:literal, host: $host:literal, source: $source:path,
            $(#[$delay_attr:meta])* desktop_delay: $desktop:ident, headless_delay: $headless:ident,
            pacing: $pacing:expr, covers: $covers:expr, homepage: $homepage:literal
        }
    ),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ValueEnum)]
        pub enum Provider {
            $(
                $(#[$enabled])*
                $(#[$variant_attr])*
                #[serde(rename = $id, alias = $alias)]
                #[value(name = $id)]
                $variant,
            )+
        }

        impl Provider {
            pub const ALL: &'static [Self] = &[
                $($(#[$enabled])* $(#[$public])* Self::$variant),+
            ];

            pub fn id(self) -> &'static str {
                match self { $($(#[$enabled])* Self::$variant => $id),+ }
            }

            pub fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|provider| provider.id() == id)
            }

            pub fn label(self) -> &'static str {
                match self { $($(#[$enabled])* Self::$variant => stringify!($variant)),+ }
            }

            pub fn base_url(self) -> &'static str {
                match self { $($(#[$enabled])* Self::$variant => concat!("https://", $host, "/")),+ }
            }

            pub fn homepage_search_url(self) -> Option<&'static str> {
                match self { $($(#[$enabled])* Self::$variant => $homepage.then_some(self.base_url())),+ }
            }

            pub fn pacing(self) -> Pacing {
                match self { $($(#[$enabled])* Self::$variant => $pacing),+ }
            }

            fn cover_policy(self) -> CoverPolicy {
                match self { $($(#[$enabled])* Self::$variant => $covers),+ }
            }

            pub fn headless_delay_key(self) -> &'static str {
                match self { $($(#[$enabled])* Self::$variant => stringify!($headless)),+ }
            }

            #[cfg(feature = "gui")]
            pub fn favicon_url(self) -> &'static str {
                match self {
                    $($(#[$enabled])* Self::$variant => concat!("https://www.google.com/s2/favicons?domain=", $host, "&sz=32")),+
                }
            }

            pub fn series_id_from_url(self, url: &Url) -> Option<String> {
                if url.scheme() != "https" {
                    return None;
                }
                match self { $($(#[$enabled])* Self::$variant => <$source as Source>::series_id(url)),+ }
            }

            pub fn chapter_id_from_url(self, url: &Url) -> Option<String> {
                if url.scheme() != "https" {
                    return None;
                }
                match self { $($(#[$enabled])* Self::$variant => <$source as Source>::chapter_id(url)),+ }
            }

            pub async fn search(
                self, client: &Client, query: &str, limit: usize, mode: SearchMode,
            ) -> Result<Vec<SearchHit>> {
                if limit == 0 {
                    return Ok(Vec::new());
                }
                match self { $($(#[$enabled])* Self::$variant => <$source as Source>::search(client, query, limit, mode).await),+ }
            }

            pub async fn list_chapters<F: Future<Output = Result<String>>>(
                self, client: &Client, url: &Url, id: &str, language: Option<&str>,
                read_html: impl FnOnce(RequestBuilder) -> F,
            ) -> Result<Vec<RemoteChapter>> {
                match self { $($(#[$enabled])* Self::$variant => <$source as Source>::chapters(client, url, id, language, read_html).await),+ }
            }

            pub async fn resolve_pages<F: Future<Output = Result<String>>>(
                self, client: &Client, url: &Url, id: &str, read_html: impl FnOnce(RequestBuilder) -> F,
            ) -> Result<Vec<Url>> {
                match self { $($(#[$enabled])* Self::$variant => <$source as Source>::pages(client, url, id, read_html).await),+ }
            }
        }

        #[cfg(feature = "gui")]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct DesktopDelays {
            $($(#[$enabled])* $(#[$delay_attr])* pub $desktop: u64,)+
            pub mangadex_page_ms: u64,
        }

        #[cfg(feature = "gui")]
        impl DesktopDelays {
            pub fn from_legacy(value: u64) -> Self {
                Self {
                    $($(#[$enabled])* $desktop: value.max(Provider::$variant.pacing().desktop_min_ms),)+
                    ..Self::default()
                }
            }

            pub fn for_provider(self, provider: Provider) -> u64 {
                let value = match provider {
                    $($(#[$enabled])* Provider::$variant => self.$desktop,)+
                };
                value.max(provider.pacing().desktop_min_ms)
            }

            pub fn for_provider_mut(&mut self, provider: Provider) -> &mut u64 {
                match provider {
                    $($(#[$enabled])* Provider::$variant => &mut self.$desktop,)+
                }
            }
        }

        #[cfg(feature = "gui")]
        impl Default for DesktopDelays {
            fn default() -> Self {
                Self {
                    $($(#[$enabled])* $desktop: Provider::$variant.pacing().request_ms,)+
                    mangadex_page_ms: DEFAULT_MANGADEX_PAGE_MS,
                }
            }
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct HeadlessDelays {
            $($(#[$enabled])* $(#[$delay_attr])* $headless: u64,)+
        }

        impl Default for HeadlessDelays {
            fn default() -> Self {
                Self {
                    $($(#[$enabled])* $headless: Provider::$variant.pacing().request_ms,)+
                }
            }
        }

        impl HeadlessDelays {
            pub fn from_env(read: impl Fn(&str) -> Option<u64>) -> Self {
                let legacy = read("RUSTYNEKO_REQUEST_DELAY_MS");
                let mut values = Self::default();
                for &provider in Provider::ALL {
                    let name = format!("RUSTYNEKO_{}_DELAY_MS", provider.id().to_ascii_uppercase());
                    let delay = read(&name).or(legacy).unwrap_or(provider.pacing().request_ms);
                    *values.for_provider_mut(provider) = delay.max(provider.pacing().headless_min_ms);
                }
                values
            }

            pub fn for_provider(self, provider: Provider) -> u64 {
                let value = match provider {
                    $($(#[$enabled])* Provider::$variant => self.$headless,)+
                };
                value.max(provider.pacing().headless_min_ms)
            }

            fn for_provider_mut(&mut self, provider: Provider) -> &mut u64 {
                match provider {
                    $($(#[$enabled])* Provider::$variant => &mut self.$headless,)+
                }
            }

            pub fn normalize(&mut self) {
                for &provider in Provider::ALL {
                    *self.for_provider_mut(provider) = self.for_provider(provider).min(MAX_REQUEST_DELAY_MS);
                }
            }
        }
    };
}

providers! {
    [] #[default] WeebCentral => {
        id: "weebcentral", alias: "weeb_central", host: "weebcentral.com", source: crate::connector::WeebCentral,
        desktop_delay: weebcentral_ms, headless_delay: weebcentral_delay_ms,
        pacing: Pacing {
            #[cfg(feature = "gui")]
            desktop_min_ms: 0,
            #[cfg(feature = "gui")]
            desktop_pages: DesktopPages::Unpaced,
            cli_page_ms: 1_200,
            cli_delay_first_page: false,
            ..Pacing::new(2_500, 900)
        },
        covers: CoverPolicy::hosts(&["temp.compsci88.com", "weebcentral.com"]), homepage: false
    },
    [] MangaDex => {
        id: "mangadex", alias: "manga_dex", host: "mangadex.org", source: crate::mangadex::MangaDex,
        desktop_delay: mangadex_ms, headless_delay: mangadex_delay_ms,
        pacing: Pacing {
            #[cfg(feature = "gui")]
            desktop_pages: DesktopPages::AtHome,
            page_referer: PageReferer::Homepage,
            page_user_agent: Some(crate::mangadex::USER_AGENT),
            ..Pacing::new(1_600, 1_600)
        },
        covers: CoverPolicy::Hidden, homepage: false
    },
    [] MangaPill => {
        id: "mangapill", alias: "manga_pill", host: "mangapill.com", source: crate::mangapill::MangaPill,
        desktop_delay: mangapill_ms, headless_delay: mangapill_delay_ms,
        pacing: Pacing { cli_delay_first_page: false, fixed_headless_page_delay: true, ..Pacing::new(1_200, 900) },
        covers: CoverPolicy::hosts(&["cdn.readdetectiveconan.com", "mangapill.com"]), homepage: false
    },
    [] MangaDot => {
        id: "mangadot", alias: "manga_dot", host: "mangadot.net", source: crate::mangadot::MangaDot,
        desktop_delay: mangadot_ms, headless_delay: mangadot_delay_ms,
        pacing: Pacing { fixed_headless_page_delay: true, ..Pacing::new(1_200, 900) },
        covers: CoverPolicy::hosts(&["mangadot.net", "mangadot.to"]), homepage: false
    },
    [] FlameComics => {
        id: "flamecomics", alias: "flame_comics", host: "flamecomics.xyz", source: crate::flamecomics::FlameComics,
        desktop_delay: flamecomics_ms, headless_delay: flamecomics_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::Remote { proxy_hosts: &["cdn.flamecomics.xyz"], proxy_path_prefix: Some("/uploads/images/series/") },
        homepage: true
    },
    [] Atsu => {
        id: "atsu", alias: "atsumaru", host: "atsu.moe", source: crate::atsu::Atsu,
        desktop_delay: atsu_ms, headless_delay: atsu_delay_ms,
        pacing: Pacing {
            page_user_agent: Some(crate::atsu::USER_AGENT),
            headless_image_user_agent: Some(crate::atsu::USER_AGENT),
            ..Pacing::new(1_500, 900)
        },
        covers: CoverPolicy::Remote { proxy_hosts: &["cdn.atsu.moe"], proxy_path_prefix: Some("/static/posters/") },
        homepage: false
    },
    [] MangaKatana => {
        id: "mangakatana", alias: "manga_katana", host: "mangakatana.com", source: crate::mangakatana::MangaKatana,
        desktop_delay: mangakatana_ms, headless_delay: mangakatana_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::Remote { proxy_hosts: &["mangakatana.com"], proxy_path_prefix: Some("/imgs/cover/") },
        homepage: false
    },
    [] Rackus => {
        id: "rackus", alias: "rackus_reads", host: "rackusreads.com", source: crate::mangastream::Rackus,
        desktop_delay: rackus_ms, headless_delay: rackus_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["rackusreads.com"]), homepage: false
    },
    [] ThunderScans => {
        id: "thunderscans", alias: "thunder_scans", host: "en-thunderscans.com", source: crate::mangastream::ThunderScans,
        desktop_delay: thunderscans_ms, headless_delay: thunderscans_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["en-thunderscans.com"]), homepage: false
    },
    [] LHTranslation => {
        id: "lhtranslation", alias: "lh_translation", host: "lhtranslation.net", source: crate::madara::LHTranslation,
        desktop_delay: lhtranslation_ms, headless_delay: lhtranslation_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["lhtranslation.net"]), homepage: false
    },
    [] ManhuaHot => {
        id: "manhuahot", alias: "manhua_hot", host: "manhuahot.com", source: crate::madara::ManhuaHot,
        desktop_delay: manhuahot_ms, headless_delay: manhuahot_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["manhuahot.com", "cdn.manhuahot.com"]), homepage: false
    },
    [] LELManga => {
        id: "lelmanga", alias: "lel_manga", host: "www.lelmanga.com", source: crate::mangastream::LELManga,
        desktop_delay: lelmanga_ms, headless_delay: lelmanga_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["www.lelmanga.com"]), homepage: false
    },
    [] SushiScans => {
        id: "sushiscans", alias: "sushi_scans", host: "sushiscan.net", source: crate::mangastream::SushiScans,
        desktop_delay: sushiscans_ms, headless_delay: sushiscans_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["sushiscan.net", "c1.sushiscan.net"]), homepage: false
    },
    [] KomikStation => {
        id: "komikstation", alias: "komik_station", host: "komikstation.org", source: crate::mangastream::KomikStation,
        desktop_delay: komikstation_ms, headless_delay: komikstation_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["komikstation.org", "img.klikcdn.com"]), homepage: false
    },
    [] MangaSushi => {
        id: "mangasushi", alias: "manga_sushi", host: "mangasushi.org", source: crate::madara::MangaSushi,
        desktop_delay: mangasushi_ms, headless_delay: mangasushi_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["mangasushi.org"]), homepage: false
    },
    [] AquaManga => {
        id: "aquamanga", alias: "aqua_manga", host: "aquamanga.io", source: crate::madara::AquaManga,
        desktop_delay: aquamanga_ms, headless_delay: aquamanga_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["aquamanga.io"]), homepage: false
    },
    [] LilyManga => {
        id: "lilymanga", alias: "lily_manga", host: "lilymanga.net", source: crate::madara::LilyManga,
        desktop_delay: lilymanga_ms, headless_delay: lilymanga_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["lilymanga.net"]), homepage: false
    },
    [] GDScans => {
        id: "gdscans", alias: "gd_scans", host: "gdscans.com", source: crate::madara::GDScans,
        desktop_delay: gdscans_ms, headless_delay: gdscans_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["gdscans.com"]), homepage: false
    },
    [] MangaEclipse => {
        id: "mangaeclipse", alias: "manga_eclipse", host: "mangaeclipse.com", source: crate::madara::MangaEclipse,
        desktop_delay: mangaeclipse_ms, headless_delay: mangaeclipse_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["mangaeclipse.com"]), homepage: false
    },
    [] MangaOwl => {
        id: "mangaowl", alias: "manga_owl", host: "mangaowl.io", source: crate::madara::MangaOwl,
        desktop_delay: mangaowl_ms, headless_delay: mangaowl_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["mangaowl.io"]), homepage: false
    },
    [] TarotScans => {
        id: "tarotscans", alias: "tarot_scans", host: "www.tarotscans.com", source: crate::madara::TarotScans,
        desktop_delay: tarotscans_ms, headless_delay: tarotscans_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["www.tarotscans.com", "cdn1.cdnformanga.xyz"]), homepage: false
    },
    [] DankeFursLesen => {
        id: "dankefurslesen", alias: "danke_furs_lesen", host: "danke.moe", source: crate::guya::DankeFursLesen,
        desktop_delay: dankefurslesen_ms, headless_delay: dankefurslesen_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::Remote { proxy_hosts: &["danke.moe"], proxy_path_prefix: Some("/media/") },
        homepage: true
    },
    [] Hachirumi => {
        id: "hachirumi", alias: "hachirumi_scans", host: "hachirumi.com", source: crate::guya::Hachirumi,
        desktop_delay: hachirumi_ms, headless_delay: hachirumi_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::Remote { proxy_hosts: &["hachirumi.com"], proxy_path_prefix: Some("/media/") },
        homepage: true
    },
    [] HniScanTrad => {
        id: "hniscantrad", alias: "hni_scantrad", host: "hni-scantrad.net", source: crate::pizzareader::HniScanTrad,
        desktop_delay: hniscantrad_ms, headless_delay: hniscantrad_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["hni-scantrad.net"]), homepage: true
    },
    [] FMTeam => {
        id: "fmteam", alias: "fm_team", host: "fmteam.fr", source: crate::pizzareader::FMTeam,
        desktop_delay: fmteam_ms, headless_delay: fmteam_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["fmteam.fr"]), homepage: true
    },
    [] LupiTeam => {
        id: "lupiteam", alias: "lupi_team", host: "lupiteam.net", source: crate::pizzareader::LupiTeam,
        desktop_delay: lupiteam_ms, headless_delay: lupiteam_delay_ms,
        pacing: Pacing::new(1_500, 900),
        covers: CoverPolicy::hosts(&["lupiteam.net"]), homepage: true
    },
    #[cfg(test)] [#[cfg(any())]] #[value(skip)] Fixture => {
        id: "fixture", alias: "fixture_source", host: "fixture.example", source: crate::fixture_provider::Fixture,
        #[serde(skip)] desktop_delay: fixture_ms, headless_delay: fixture_delay_ms,
        pacing: Pacing::new(1_350, 900), covers: CoverPolicy::hosts(&["fixture.example"]), homepage: true
    },
}

impl Provider {
    pub fn from_series_url(raw: &str) -> Option<Self> {
        let url = Url::parse(raw).ok()?;
        Self::ALL
            .iter()
            .copied()
            .find(|provider| provider.series_id_from_url(&url).is_some())
    }

    #[cfg(any(feature = "gui", test))]
    pub fn from_homepage_query(raw: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|provider| provider.matches_homepage_query(raw))
    }

    pub fn matches_homepage_query(self, raw: &str) -> bool {
        self.homepage_search_url()
            .is_some_and(|url| raw.trim().trim_end_matches('/') == url.trim_end_matches('/'))
    }

    pub fn search_cover_url(self, raw: &str) -> Option<Url> {
        self.cover_policy().search_url(raw)
    }

    pub fn proxy_cover_url(self, raw: &str) -> Option<Url> {
        self.cover_policy().proxy_url(raw)
    }

    /// Accept chapter markers from either the desktop or web library.
    pub fn chapter_marker(self, raw: &str) -> String {
        Url::parse(raw)
            .ok()
            .and_then(|url| self.chapter_id_from_url(&url))
            .unwrap_or_else(|| raw.to_owned())
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.id())
    }
}

/// Skip unsupported sources in saved lists while still validating supported entries.
pub fn decode_saved_series<T: serde::de::DeserializeOwned>(
    mut entries: Vec<serde_json::Value>,
    provider_path: &str,
) -> serde_json::Result<(Vec<T>, usize)> {
    let total = entries.len();
    entries.retain(|entry| match entry.pointer(provider_path) {
        Some(value @ serde_json::Value::String(_)) => Provider::deserialize(value).is_ok(),
        _ => true,
    });
    let unsupported = total - entries.len();
    let series = serde_json::from_value(serde_json::Value::Array(entries))?;
    Ok((series, unsupported))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_matches_cli_and_saved_ids() {
        assert_eq!(Provider::ALL, Provider::value_variants());
        assert_eq!(Provider::ALL[0], Provider::default());
        for &provider in Provider::ALL {
            let id = provider.id();
            assert_eq!(Provider::from_id(id), Some(provider));
            assert_eq!(Provider::from_str(id, false).unwrap(), provider);
            assert_eq!(serde_json::to_value(provider).unwrap(), id);
            assert_eq!(Url::parse(provider.base_url()).unwrap().scheme(), "https");
        }
        assert_eq!(Provider::ALL.len(), 26);
        for (alias, provider) in [
            ("weeb_central", Provider::WeebCentral),
            ("manga_dex", Provider::MangaDex),
            ("manga_pill", Provider::MangaPill),
            ("manga_dot", Provider::MangaDot),
            ("flame_comics", Provider::FlameComics),
            ("atsumaru", Provider::Atsu),
            ("manga_katana", Provider::MangaKatana),
            ("rackus_reads", Provider::Rackus),
            ("thunder_scans", Provider::ThunderScans),
            ("lh_translation", Provider::LHTranslation),
            ("manhua_hot", Provider::ManhuaHot),
            ("lel_manga", Provider::LELManga),
            ("sushi_scans", Provider::SushiScans),
            ("komik_station", Provider::KomikStation),
            ("manga_sushi", Provider::MangaSushi),
            ("aqua_manga", Provider::AquaManga),
            ("lily_manga", Provider::LilyManga),
            ("gd_scans", Provider::GDScans),
            ("manga_eclipse", Provider::MangaEclipse),
            ("manga_owl", Provider::MangaOwl),
            ("tarot_scans", Provider::TarotScans),
            ("danke_furs_lesen", Provider::DankeFursLesen),
            ("hachirumi_scans", Provider::Hachirumi),
            ("hni_scantrad", Provider::HniScanTrad),
            ("fm_team", Provider::FMTeam),
            ("lupi_team", Provider::LupiTeam),
        ] {
            assert_eq!(
                Provider::deserialize(serde_json::json!(alias)).unwrap(),
                provider
            );
            assert_eq!(Provider::from_id(alias), None);
        }
    }

    #[test]
    fn homepage_lookup_only_selects_registered_homepage_searches() {
        for query in ["https://flamecomics.xyz", " https://flamecomics.xyz/ "] {
            assert_eq!(
                Provider::from_homepage_query(query),
                Some(Provider::FlameComics)
            );
        }
        for query in [
            "https://weebcentral.com/",
            "https://flamecomics.xyz/browse",
            "http://flamecomics.xyz/",
            "https://flamecomics.xyz.example/",
            "https://fixture.example/",
        ] {
            assert_eq!(Provider::from_homepage_query(query), None);
        }
    }

    #[test]
    fn cover_policy_validates_browser_urls_and_scopes_proxy_hosts() {
        for (provider, url) in [
            (
                Provider::WeebCentral,
                "https://temp.compsci88.com/covers/example.jpg",
            ),
            (
                Provider::MangaPill,
                "https://cdn.readdetectiveconan.com/example.jpg",
            ),
            (
                Provider::MangaDot,
                "https://mangadot.to/uploads/example.jpg",
            ),
            (
                Provider::FlameComics,
                "https://cdn.flamecomics.xyz/uploads/images/series/10/cover.webp?2",
            ),
            (
                Provider::Rackus,
                "https://rackusreads.com/wp-content/uploads/2024/09/cover.webp",
            ),
            (
                Provider::ThunderScans,
                "https://en-thunderscans.com/wp-content/uploads/2026/03/cover.webp",
            ),
            (
                Provider::LHTranslation,
                "https://lhtranslation.net/wp-content/uploads/2023/11/cover.jpg",
            ),
            (
                Provider::ManhuaHot,
                "https://cdn.manhuahot.com/uploads/cover.jpg",
            ),
            (
                Provider::DankeFursLesen,
                "https://danke.moe/media/manga/sample/cover.png",
            ),
            (
                Provider::HniScanTrad,
                "https://hni-scantrad.net/storage/comics/sample/cover.jpg",
            ),
            (
                Provider::TarotScans,
                "https://cdn1.cdnformanga.xyz/uploads/cover.webp",
            ),
            (
                Provider::MangaKatana,
                "https://mangakatana.com/imgs/cover/04e/01/dc9fd.jpg",
            ),
        ] {
            assert!(provider.search_cover_url(url).is_some());
            assert!(provider.proxy_cover_url(url).is_some());
        }
        let offsite = "https://image.example/covers/manga.jpg";
        assert!(Provider::MangaPill.search_cover_url(offsite).is_some());
        assert!(Provider::MangaPill.proxy_cover_url(offsite).is_none());
        for url in [
            "http://temp.compsci88.com/covers/example.jpg",
            "https://name:password@temp.compsci88.com/covers/example.jpg",
            "file:///profile/cover.jpg",
        ] {
            assert!(https_cover_url(url).is_none(), "{url}");
            assert!(
                Provider::WeebCentral.search_cover_url(url).is_none(),
                "{url}"
            );
            assert!(
                Provider::WeebCentral.proxy_cover_url(url).is_none(),
                "{url}"
            );
        }
        for url in [
            "https://cdn.flamecomics.xyz.example/uploads/images/series/10/cover.webp",
            "https://cdn.flamecomics.xyz:444/uploads/images/series/10/cover.webp",
            "https://cdn.flamecomics.xyz/uploads/images/series-old/10/cover.webp",
        ] {
            assert!(
                Provider::FlameComics.proxy_cover_url(url).is_none(),
                "{url}"
            );
        }
        let mangadex = "https://uploads.mangadex.org/covers/example.jpg";
        assert!(Provider::MangaDex.search_cover_url(mangadex).is_none());
        assert!(Provider::MangaDex.proxy_cover_url(mangadex).is_none());
    }

    #[test]
    fn headless_delay_overrides_keep_the_legacy_fallback_and_source_minimums() {
        let delays = HeadlessDelays::from_env(|key| match key {
            "RUSTYNEKO_REQUEST_DELAY_MS" => Some(800),
            "RUSTYNEKO_MANGADOT_DELAY_MS" => Some(1_800),
            "RUSTYNEKO_FLAMECOMICS_DELAY_MS" => Some(61_000),
            _ => None,
        });
        assert_eq!(delays.for_provider(Provider::WeebCentral), 900);
        assert_eq!(delays.for_provider(Provider::MangaDex), 1_600);
        assert_eq!(delays.for_provider(Provider::MangaDot), 1_800);
        assert_eq!(delays.for_provider(Provider::FlameComics), 61_000);
        let mut saved = delays;
        saved.normalize();
        assert_eq!(saved.for_provider(Provider::FlameComics), 60_000);
    }

    #[test]
    fn identifies_mangadot_series_and_chapters() {
        assert_eq!(
            Provider::from_series_url("https://mangadot.net/manga/123/berserk"),
            Some(Provider::MangaDot)
        );
        assert_eq!(
            Provider::from_series_url("https://mangadot.to/manga/123"),
            Some(Provider::MangaDot)
        );
        assert_eq!(
            Provider::MangaDot.chapter_id_from_url(
                &Url::parse("https://mangadot.net/chapter/456?source=official").unwrap()
            ),
            Some("456".to_owned())
        );
    }

    #[test]
    fn rejects_lookalike_domains_and_invalid_provider_paths() {
        assert_eq!(
            Provider::from_series_url("https://notmangadot.net/manga/123"),
            None
        );
        assert_eq!(
            Provider::from_series_url("https://mangadot.net/manga/not-numeric"),
            None
        );
        assert_eq!(
            Provider::MangaDot
                .chapter_id_from_url(&Url::parse("https://mangadot.net/chapter/nope").unwrap()),
            None
        );
    }
}
