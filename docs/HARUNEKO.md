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

## Offline prototype

The [Rust parser](../native/src/mangastream_prototype.rs) takes HTML for the catalog, series and reader and returns RustyNeko search hits, chapter metadata and ordered page URLs. The [fixtures](../native/fixtures/mangastream) cover duplicate links, cross-origin URLs, alternate ports, credentials, tracking parameters, relative image paths, lazy image attributes, and reader-scoped `noscript` fallback. The parser stops at verification interstitials and reports a reader without static images. This work runs in Cargo tests with either feature configuration.

LianScans and Stray Fansub use the three default CSS methods and have no site-specific fetch overrides in their pinned connector declarations. The upstream Stray Fansub test omits its image assertion because login is required. LianScans was the first candidate for a live template check. The prototype remains test-only. [LianScans declaration](https://github.com/manga-download/haruneko/blob/835ca75c378c1ffb7230f098c2b65199e51c105b/web/src/engine/websites/LianScans.ts) · [Stray Fansub fixture](https://github.com/manga-download/haruneko/blob/835ca75c378c1ffb7230f098c2b65199e51c105b/web/src/engine/websites/StrayFansub_e2e.ts)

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
