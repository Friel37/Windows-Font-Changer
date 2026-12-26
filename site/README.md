# Windows Font Changer website (`site/`)

A one-page static marketing site for the app. No build step and no runtime framework: the
folder is served as-is. The only JavaScript is the Google Analytics tag and a small consent
script (`consent.js`), and the page renders completely without either.

## Files

| Path | Purpose |
|---|---|
| `index.html` | The whole page: Google Analytics tag (`G-X6SQ55V3T5`) with Consent Mode defaults, consent banner markup, meta/Open Graph tags, JSON-LD (`WebSite`, `SoftwareApplication`, `HowTo`, `FAQPage`), and all content |
| `consent.js` | Analytics consent: shows the banner on a first visit, grants or denies consent, remembers the choice, and reopens the banner from "Privacy choices" in the footer |
| `styles.css` | Design tokens, light/dark themes, layout, components |
| `assets/screenshots/` | AVIF, WebP, and PNG versions of `docs/screenshots/*.png` at 720 and 1440 px |
| `assets/og-image.png` | 1200×630 social sharing card |
| `favicon.ico`, `assets/icon*.png`, `assets/apple-touch-icon.png` | Icons generated from `windows-font-changer.ico` |
| `assets/fonts/` | Self-hosted Plus Jakarta Sans (latin, variable 400–800) + its SIL OFL license |
| `robots.txt`, `sitemap.xml`, `llms.txt` | Crawler hints, sitemap, and a plain-text summary for AI answer engines |
| `_headers` | Cloudflare static-assets rules: security headers and asset caching |
| `tools/build_assets.py` | Rebuilds the images and icons from the app icon and `docs/screenshots/` (needs Pillow) |
| `tools/check_site.py` | Metadata, heading, link, asset, and FAQ/JSON-LD consistency checks (standard library only) |

## Preview locally

```bash
python -m http.server 8000 --directory site
# open http://localhost:8000
```

## Deploy on Cloudflare (Workers static assets)

The site is a plain static folder, so Cloudflare deploys it with no build step.

1. Cloudflare dashboard → **Workers & Pages → Create → Workers → Connect to Git**, pick
   `Friel37/Windows-Font-Changer`.
2. Build settings: **Framework preset: Static**, **Build command: (leave empty)**,
   **Build output directory: `site`**. Cloudflare runs `npx wrangler deploy`, which reads
   `site/` as static assets. Every push to `main` deploys automatically.
3. Open the worker → **Settings → Domains & Routes → Add → Custom Domain** →
   `windowsfontchanger.com` (the apex). Cloudflare creates the DNS record and certificate.
4. **Set up `www` → apex:** in the `windowsfontchanger.com` zone, add a proxied DNS record
   `CNAME www → windowsfontchanger.com`, then create a **Redirect Rule** (Rules → Redirect
   Rules → Create rule, or use the "Redirect from WWW to Root" template):
   - When: hostname equals `www.windowsfontchanger.com`
   - Then: dynamic redirect to `concat("https://windowsfontchanger.com", http.request.uri.path)`
   - Status code **301**, preserve query string.
5. Under the zone's **SSL/TLS → Edge Certificates**, make sure **Always Use HTTPS** is on.

> `_redirects` files on Workers static assets only accept **relative** URLs (for example
> `/old /new 301`). Domain-level redirects like `https://www…/* https://apex/:splat 301`
> are rejected at deploy time (`Invalid _redirects configuration … Only relative URLs are
> allowed`, code 100324), which is why the `www` redirect lives in a zone Redirect Rule
> instead. `tools/check_site.py` enforces the relative-only rule if a `_redirects` file is
> ever added.

After the first deploy, submit `https://windowsfontchanger.com/sitemap.xml` in Google Search
Console and Bing Webmaster Tools, and verify the domain in both.

### Domains and URLs

Every absolute URL in the site points at `https://windowsfontchanger.com/` (in `index.html`:
canonical, `og:url`, `og:image`, `twitter:image`, and the JSON-LD block; also `sitemap.xml`,
`robots.txt`, and `llms.txt`). If the domain ever changes, find and replace
`https://windowsfontchanger.com` in those four files and re-run
`python site/tools/check_site.py` — it fails if the canonical URL, `og:url`, sitemap, and
robots.txt drift apart.

> `robots.txt` only counts when it is served from the root of the domain, which it now is;
> on a `*.workers.dev` or `*.pages.dev` URL it would be ignored.

## Keyword map

Every question below is real search phrasing, not meta keywords. The phrases appear in
headings, body copy, `alt` text, structured data, and the FAQ.

| Search intent | Where it is targeted |
|---|---|
| change font in windows (head term) | `<title>`, meta description, H1, hero lead, `WebSite` and `SoftwareApplication` schema |
| change font in windows 11 / windows 10 | H1, title, FAQ 1–2, `HowTo` steps |
| how to change font in windows 11 / 10 | H2 "How to change the font in Windows 11 or 10", the three steps, `HowTo` schema, FAQ 1–2 |
| windows font changer / free font changer for windows | Title suffix, brand name, `SoftwareApplication` schema, download section |
| change windows font without registry / regedit | H2 "Change the Windows font without the Registry Editor", comparison table, FAQ 4 |
| change system font windows 11 | Manual section, features, FAQ 3, 11 |
| change desktop icon font in windows | Elements table (Desktop icons), FAQ 5 |
| change file explorer font in windows 11 | Callout, feature card, System UI row, FAQ 6 |
| change title bar / menu / message box / status bar / palette title font | Elements table rows, features, meta description |
| restore default windows font / reset windows font | Feature "Automatic backup and snapshots", FAQ 8, FAQ 13 |
| google fonts windows / install fonts windows 11 | Feature "Google Fonts built in", FAQ 9 |
| windows font changer download / install | Download section (spec list, SmartScreen and VCRUNTIME140.dll help), FAQ 14 |
| is windows font changer safe / free / admin rights | FAQ 10, 11; facts strip |
| default font windows 11 | FAQ 13 |
| why no font option in windows settings / font not changing in apps | FAQ 3, FAQ 7, table note |

Long-tail questions live in the FAQ `<details>` elements. The same text is mirrored in the
`FAQPage` JSON-LD; `tools/check_site.py` fails if the two ever differ.

## Editing notes

- **Version bumps:** update `1.1.0` in `index.html` (hero note, spec list, footer, and the
  `softwareVersion` in JSON-LD), `sitemap.xml` `lastmod`, and `llms.txt` if relevant.
- **FAQ changes:** edit the `<details>` block and the matching `FAQPage` entry together.
- **Images and icons:** `python site/tools/build_assets.py --font "PlusJakartaSans[wght].ttf"`
  regenerates everything from `docs/screenshots/` and `windows-font-changer.ico`. The font
  argument (downloadable from <https://github.com/google/fonts/tree/main/ofl/plusjakartasans>)
  is only used to draw the social card text.
- **Analytics and consent:** the page loads Google Analytics 4 with measurement ID
  `G-X6SQ55V3T5` via gtag.js in `index.html`. Consent Mode v2 starts with
  `analytics_storage: 'denied'` (and all ad signals denied), so GA sets no cookies or identifiers
  until the visitor clicks **Accept**. `consent.js` shows the discreet bottom banner to
  first-time visitors, remembers the choice in `localStorage` (`wfc-analytics-consent`), and
  reopens the banner from **Privacy choices** in the footer so a choice can be changed at any
  time. The banner intentionally does not auto-dismiss: consent has to be an explicit choice.
  To change the ID, update both occurrences in `index.html` and `GA_ID` in
  `tools/check_site.py`.
- **Checks:** `python site/tools/check_site.py` verifies title/description lengths, required
  meta tags, a single H1 with no heading skips, in-page anchors, local assets, image `alt` and
  dimensions, that scripts are limited to the Google Analytics tag and `consent.js`,
  that consent defaults to denied and the banner markup exists, sitemap/robots consistency,
  and FAQ schema parity.

## Design system

Generated with the `ui-ux-pro-max` skill and adapted to the app itself so the page and the
screenshots look like one product:

- **Style:** Minimalism & Swiss style — generous whitespace, 1 px borders, grid-based layout,
  one deep-blue accent, no decorative gradients or icons-as-emoji. Inline Lucide-style SVG icons
  with `aria-hidden` on decorative ones.
- **Colour:** taken from `src/theme.rs` (light `#234faa` accent, `#1b2331` ink, `#f7f9fc`
  surface; dark `#9db8ff` accent on `#11151d`). All text pairs were checked for WCAG AA
  contrast (4.5:1+) in both themes; tokens switch automatically with
  `prefers-color-scheme`.
- **Type:** self-hosted Plus Jakarta Sans (variable 400–800), preloaded, `font-display: swap`;
  fallback is Segoe UI / system-ui.
- **Motion:** 180 ms hover/focus transitions only, all disabled under
  `prefers-reduced-motion`; content is fully visible without JavaScript (the only scripts are
  the Google Analytics tag and `consent.js`).
- **Accessibility:** skip link, 44 px minimum targets, visible 3 px focus rings, sticky header
  offset via `scroll-padding-top`, native `<details>` FAQ, scrollable tables exposed as
  labelled regions, `role="list"` on lists without markers for Safari/VoiceOver.
