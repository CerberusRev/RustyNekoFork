# HaruNeko connector feasibility

This audit uses HaruNeko revision [`835ca75c378c1ffb7230f098c2b65199e51c105b`](https://github.com/manga-download/haruneko/tree/835ca75c378c1ffb7230f098c2b65199e51c105b), dated 2026-12-17. The prototype covers the default static HTML subset of WordPress MangaStream using RustyNeko's existing Rust HTML parser and data types.

## Licensing and attribution

The pinned HaruNeko tree has a root Unlicense, the same license RustyNeko declares. For this prototype the reused material is the MangaStream CSS selectors and the image attribute priority. Keep the pinned upstream reference with this work if the parser is later promoted. The HTML fixtures are original and use reserved example domains. No upstream JavaScript, theme code, site assets, or manga pages are included. [HaruNeko Unlicense](https://github.com/manga-download/haruneko/blob/835ca75c378c1ffb7230f098c2b65199e51c105b/UNLICENSE) · [MangaStream decorators](https://github.com/manga-download/haruneko/blob/835ca75c378c1ffb7230f098c2b65199e51c105b/web/src/engine/websites/decorators/WordPressMangaStream.ts) · [RustyNeko license](../UNLICENSE)

Before reusing other families, inspect the selected files and any external code or assets they call or carry. This audit covers the upstream license and the material used in this prototype.

## Inventory and compatibility

The pinned tree contains 797 top-level TypeScript modules in `web/src/engine/websites` after excluding `_index.ts` and `*_e2e.ts`. Of those, 549 explicitly use the manga media tag. Their direct imports reference 32 distinct template helpers and 10 distinct decorator families, excluding `Common`. At least one such reference appears in 271 manga-tagged modules. Some modules import from more than one family, so the rows overlap.

| Family or group | Manga-tagged modules | Porting implications |
| --- | ---: | --- |
| WordPress Madara | 74 | CSS and AJAX variants share a helper. Review each site's listing and reader path. Some reader variants use site scripts. |
| WordPress MangaStream | 35 | Two modules use the default CSS catalog, chapter and page methods without fetch overrides. This is the subset prototyped here. |
| ComiciViewer | 18 | Uses JSON alongside browser initialization. A native port needs independent evidence that its public workflow works without browser state. |
| CoreView | 18 | Viewer helper usage is a lead. Individual site setup and image access still need review. |
| NiaddBase | 14 | HTML parsing and browser-assisted paths coexist. Review the page path selected by each site. |
| Grouple | 12 | Check mirror and per-site overrides before grouping sites under one native implementation. |
| Other named helpers | 102 | The remaining 36 helpers include static HTML, AJAX or JSON, and browser-dependent code. Classify the actual catalog, chapter and page path for each candidate. |
| No named family import | 278 modules | Includes standalone connectors, modules using only `Common`, and reuse outside the direct relative imports counted here. |

The counts measure source references. Live availability, permissions, language coverage and compatibility with the native downloader still need independent checks. Prioritize public HTML or JSON routes covered by fixtures. Defer variants that require a login, verification, paywall, DRM, or execution of site code.

### Reproduce the counts

Run this from the pinned HaruNeko checkout with Python 3. It inspects text without running upstream code.

```python
from collections import Counter
from pathlib import Path
import re

root = Path("web/src/engine/websites")
modules = [
    path for path in root.glob("*.ts")
    if path.stem != "_index" and not path.stem.endswith("_e2e")
]
manga = {}
for path in modules:
    source = path.read_text(encoding="utf-8-sig")
    if re.search(r"\bTags\.Media\.Manga\b", source):
        manga[path.stem] = source

family_import = re.compile(r"""\bfrom\s*['"]\./(templates|decorators)/([\w]+)['"]""")
references = {
    site: {(kind, family) for kind, family in family_import.findall(source) if family != "Common"}
    for site, source in manga.items()
}
print(len(modules), len(manga), sum(bool(refs) for refs in references.values()))
print(Counter(pair for refs in references.values() for pair in refs).most_common())
```

## Production template engines (MangaStream, Madara, Guya & PizzaReader)

The offline MangaStream prototype was promoted into four reusable config-driven pure-Rust engines following the pinned `835ca75c378c1ffb7230f098c2b65199e51c105b` CSS selectors and API conventions, with strict HTTPS/host validation, no script execution, and immediate stops on browser verification interstitials:

- **MangaStream ([mangastream.rs](../native/src/mangastream.rs))**: Supports `/?s=<query>` search cards with covers, `ListMode` single-page catalog filtering (for sites where `/?s=` is challenged while `/manga/?list` is public), configurable chapter selectors (including `div#chapterlist ul li a[href]` to skip locked/coin chapters), static reader images, reader-scoped `<noscript>` HTML fallback (preferring richer lists over single-page SSR previews), and static JSON extraction from `ts_reader.run({...})`. Offline fixtures live in [native/fixtures/mangastream](../native/fixtures/mangastream).
- **Madara ([madara.rs](../native/src/madara.rs))**: Supports `/?s=<query>&post_type=wp-manga` search cards with lazy cover extraction, `ChapterMode::Html`, `ChapterMode::AjaxV2` (`POST <series>/ajax/chapters/`), `ChapterMode::AjaxV1` (`POST /wp-admin/admin-ajax.php`), `select#single-pager` detection with automatic `?style=list` fallback, and whitespace-trimmed lazy page attributes. Offline fixtures live in [native/fixtures/madara](../native/fixtures/madara).
- **Guya ([guya.rs](../native/src/guya.rs))**: Pure-JSON REST engine (`/api/get_all_series`, `/api/series/<slug>`, `/media/manga/<slug>/chapters/<folder>/<group>/<page>`) with homepage browsing, preferred scanlation group selection, Unix release dates, and strict `/media/` path checks. Offline fixtures live in [native/fixtures/guya](../native/fixtures/guya).
- **PizzaReader ([pizzareader.rs](../native/src/pizzareader.rs))**: Pure-JSON REST engine (`/api/comics`, `/api/comics/<slug>`, `/api/read/...`) with homepage browsing, Laravel `0`/`1` and boolean `hidden`/`licensed` filtering, and strict HTTPS image validation. Offline fixtures live in [native/fixtures/pizzareader](../native/fixtures/pizzareader).

## Phase 4 live checks (10 → 25 verified native sources), 2026-12-17 UTC

Nineteen template-driven sources from the pinned HaruNeko revision (4 in PR #8 to reach 10 total, plus 15 in the 25-site expansion) were verified end-to-end via the native `rustyneko` CLI (`search`, `chapters`, and full `download --cbz` with ZIP and image magic-byte validation) and registered in [provider.rs](../native/src/provider.rs):

| Source | Engine | Verified behavior (2026-12-17 UTC) | Live CBZ smoke download |
| --- | --- | --- | --- |
| **Rackus** (`rackusreads.com`) | `mangastream` | `/?s=streamer` search + 90 chapters + static reader images | Chapter 89: 9 WebP pages, 3,271,384 bytes |
| **ThunderScans** (`en-thunderscans.com`) | `mangastream` | `/?s=kukuku` search + 41 free chapters (locked skipped) + `ts_reader.run` | Chapter 40.1: 13 WebP pages, 2,331,169 bytes |
| **LELManga** (`www.lelmanga.com`) | `mangastream` | `/?s=gyaru` search + chapters + full `<noscript>`/`ts_reader.run` over SSR preview | Chapter 9: 13 WebP pages, 3,099,393 bytes |
| **SushiScans** (`sushiscan.net`) | `mangastream` | `/?s=dandadan` search + chapters + `ts_reader.run` (`.sushiscan.net` CDN) | Chapitre 231.5: 1 WebP page, 3,036,280 bytes |
| **KomikStation** (`komikstation.org`) | `mangastream` (`ListMode`) | `/manga/?list` catalog filter + 94 chapters + `img.klikcdn.com` pages | Chapter 90: 51 JPEG pages, 7,844,185 bytes |
| **LHTranslation** (`lhtranslation.net`) | `madara` (`AjaxV2`) | `/?s=demon` search + 28 AJAX v2 chapters + `select#single-pager` -> `?style=list` | Chapter 20: 27 JPEG pages, 28,459,429 bytes |
| **ManhuaHot** (`manhuahot.com`) | `madara` (`Html`) | `/?s=destined` search + 85 HTML chapters + `cdn.manhuahot.com` pages | Chap 84: 4 JPEG pages, 2,664,004 bytes |
| **MangaSushi** (`mangasushi.org`) | `madara` (`AjaxV2`) | `/?s=white mage` search + 83 AJAX v2 chapters + same-origin pages | Chapter 57.2: 12 JPEG pages, 9,429,877 bytes |
| **AquaManga** (`aquamanga.io`) | `madara` (`AjaxV2`) | `/?s=murim` search + AJAX v2 chapters (3-segment paths) + WebP pages | Chapter 6: 101 WebP pages, 8,676,576 bytes |
| **LilyManga** (`lilymanga.net`) | `madara` (`AjaxV2`) | `/?s=wolf` search (`/comic/` prefix) + AJAX v2 chapters + WebP pages | Episode 09: 110 WebP pages, 9,750,872 bytes |
| **GDScans** (`gdscans.com`) | `madara` (`AjaxV2`) | `/?s=villain` search + AJAX v2 chapters (`volume-1/ch-1-1`) + WebP pages | Vol. 1 Ch. 1.1: 23 WebP pages, 5,501,859 bytes |
| **MangaEclipse** (`mangaeclipse.com`) | `madara` (`Html`) | `/?s=emperor` search + HTML chapters + same-origin JPEG pages | Chapter 6: 17 JPEG pages, 6,055,808 bytes |
| **MangaOwl** (`mangaowl.io`) | `madara` (`AjaxV2`) | `/?s=the` search (`/read-1/` prefix) + AJAX v2 chapters + JPEG pages | Chapter 42.5: 15 JPEG pages, 1,760,370 bytes |
| **TarotScans** (`www.tarotscans.com`) | `madara` (`AjaxV2`) | `/?s=skill` search + 38 AJAX v2 chapters + `.cdnformanga.xyz` WebP pages | Chapter 71: 10 WebP pages, 1,198,121 bytes |
| **DankeFursLesen** (`danke.moe`) | `guya` | `/api/get_all_series` (656 series) + `/api/series/<slug>` + PNG pages | Chapter 0: 2 PNG pages, 2,210,530 bytes |
| **Hachirumi** (`hachirumi.com`) | `guya` | `/api/get_all_series` (110 series) + `/api/series/<slug>` + PNG pages | Chapter 1: 5 PNG pages, 1,815,047 bytes |
| **HniScanTrad** (`hni-scantrad.net`) | `pizzareader` | `/api/comics` + `/api/comics/<slug>` (134 chapters) + JPEG pages | Vol. 13 Ch. 130: 17 JPEG pages, 9,353,711 bytes |
| **FMTeam** (`fmteam.fr`) | `pizzareader` | `/api/comics` (20 comics) + 157 chapters + PNG pages | Chapter 153: 26 PNG pages, 32,700,312 bytes |
| **LupiTeam** (`lupiteam.net`) | `pizzareader` | `/api/comics` + 95 chapters + JPEG pages | Vol. 30 Ch. 257: 26 JPEG pages, 6,676,820 bytes |
| **MangaKatana** (`mangakatana.com`) | bespoke (`mangakatana.rs`) | `/?search=...` (both card results and exact-match redirects) + chapters with update dates + static `thzq` array (`i1.mangakatana.com`) | *Tomo-chan* Ch. 953: 192,553-byte valid JPEG CBZ (plus multi-page verified on *One Piece* Ch. 1201, 18 pages) |

LianScans (`www.lianscans.com`, upstream image-host outage) and MagicalTranslators (`mahoushoujobu.com`, repeated page-body read timeouts across two independent series) were excluded from production registration.

## LianScans live check, 2026-12-17 UTC

- The public list-mode catalog returned HTTP 200. The Rust parser yielded 731 unique titles and one case-insensitive match for *LIAN Short Yuri Collection*. The series page listed 16 chapters in site order, from 16 to 1. [Catalog](https://www.lianscans.com/manga/list-mode/) · [Series](https://www.lianscans.com/manga/lian-short-yuri-collection/)
- The chapter 1 reader returned two HTTPS image URLs in a public `noscript` block. The original Rust prototype found zero images because the HTML parser represents this block as text. The updated parser read both URLs in the same order as the inline reader data, using the public HTML fallback and no script execution. Chapter 16 listed eight URLs in its `noscript` block. [Chapter 1](https://www.lianscans.com/lian-short-yuri-collection-chapter-01-bahasa-indonesia/) · [Chapter 16](https://www.lianscans.com/lian-short-yuri-collection-chapter-16-bahasa-indonesia/)
- Both chapter 1 URLs and the first chapter 16 URL on `wsrv.nl` returned HTTP 200 and the same 7,178-byte, 240 × 240 JPEG labeled “Thumbnail Temporarily Unavailable.” The first original URL published on the linked Imgbox page also returned a 240 × 240 unavailable-thumbnail JPEG. Catalog, chapter order and URL extraction are verified. Production registration depends on a successful transfer of an actual chapter page.

The LianScans homepage attributes the site-wide image outage to its image host going offline on July 24, 2026. The operator says they are on hiatus and gives no restoration date. This explains why multiple reader image URLs returned placeholders during the December check. [LianScans homepage notice](https://www.lianscans.com/)

A synthetic offline fixture covers the reader fallback. Keep conversion as a development-time option if more sites demonstrate the same template behavior in fixtures.

## Atsu live check, 2026-12-17 UTC

Atsu uses a JSON API for catalog search, chapter listings and reader manifests. The pinned HaruNeko connector refers to the site as Atsumaru. [Pinned Atsumaru connector](https://github.com/manga-download/haruneko/blob/835ca75c378c1ffb7230f098c2b65199e51c105b/web/src/engine/websites/Atsumaru.ts)

- A public title query with `query_by=title` returned two results for *Witch Hat Atelier*, including the series in the upstream fixture. The series response listed 242 entries across 139 chapter numbers. The chapter 99 manifest returned 17 AVIF paths in page order. [Series](https://atsu.moe/manga/2VgNt) · [Reader](https://atsu.moe/read/2VgNt/prIIkU)
- The initial Python probe received HTTP 403 on the same-origin path and HTTP 403 with Cloudflare error 1010 from the image CDN. A follow-up `reqwest` probe using the app-identifying `RustyNeko` User-Agent (`RustyNeko/0.1.0`) received HTTP 200 and downloaded all 17 AVIF pages into a valid CBZ archive.

The test-only prototype was superseded by the production connector in [PR #7](https://github.com/CerberusRev/RustyNekoFork/pull/7) (merged at `139f590`). The native implementation maps catalog and chapter responses to RustyNeko's shared types, preserves chapter editions and manifest page order, validates that every page path belongs to the requested chapter on the fixed CDN, and preserves AVIF pages in CBZ archives (the built-in desktop reader currently lacks AVIF decoding). [Provider](../native/src/atsu.rs) · [Fixtures](../native/fixtures/atsu)
