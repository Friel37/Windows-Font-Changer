"""Sanity checks for the static site (no third-party packages).

Usage (from the repository root):
    python site/tools/check_site.py

Checks metadata lengths, heading order, local links and assets, image
attributes, and that the FAQ JSON-LD matches the visible FAQ text.
"""

from __future__ import annotations

import html as html_lib
import json
import re
import sys
import xml.etree.ElementTree as ET
from html.parser import HTMLParser
from pathlib import Path

SITE = Path(__file__).resolve().parents[1]
HTML_FILE = SITE / "index.html"
GA_ID = "G-X6SQ55V3T5"
problems: list[str] = []


def check(ok: bool, message: str) -> None:
    if not ok:
        problems.append(message)


class Collector(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.ids: set[str] = set()
        self.hrefs: list[str] = []
        self.srcs: list[str] = []
        self.srcsets: list[str] = []
        self.metas: dict[str, str] = {}
        self.links: list[dict[str, str]] = []
        self.headings: list[tuple[int, str]] = []
        self.images: list[dict[str, str | None]] = []
        self.jsonld: list[str] = []
        self.scripts: list[tuple[dict[str, str | None], str]] = []
        self.faq: list[tuple[str, str]] = []
        self._capture: str | None = None
        self._buf: list[str] = []
        self._in_summary = False
        self._faq_q = ""
        self._faq_a: list[str] = []
        self._script_attrs: dict[str, str | None] | None = None
        self._details_depth = 0
        self._heading_level = 0

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        a = dict(attrs)
        if a.get("id"):
            self.ids.add(a["id"])
        if tag == "a" and a.get("href"):
            self.hrefs.append(a["href"])
        if tag == "img":
            self.images.append(a)
            if a.get("src"):
                self.srcs.append(a["src"])
        if tag == "source" and a.get("srcset"):
            self.srcsets.append(a["srcset"])
        if tag == "meta":
            key = a.get("name") or a.get("property")
            if key:
                self.metas[key] = a.get("content", "")
        if tag == "link":
            self.links.append(a)
            if a.get("rel") == "preload" and a.get("href"):
                self.srcs.append(a["href"])
        if tag in {"h1", "h2", "h3", "h4", "h5", "h6"}:
            self._capture = "heading"
            self._buf = []
            self._heading_level = int(tag[1])
        if tag == "details":
            self._details_depth += 1
            self._faq_q = ""
            self._faq_a = []
        if tag == "summary":
            self._in_summary = True
        if tag == "script":
            self._script_attrs = a
            self._buf = []
            self._capture = "script"

    def handle_endtag(self, tag: str) -> None:
        if self._capture == "heading" and tag == f"h{self._heading_level}":
            text = re.sub(r"\s+", " ", "".join(self._buf)).strip()
            self.headings.append((self._heading_level, text))
            self._capture = None
        if tag == "summary":
            self._in_summary = False
        if tag == "details":
            q = re.sub(r"\s+", " ", self._faq_q).strip()
            a = re.sub(r"\s+", " ", "".join(self._faq_a)).strip()
            self.faq.append((q, a))
            self._details_depth -= 1
        if self._capture == "script" and tag == "script":
            assert self._script_attrs is not None
            self.scripts.append((self._script_attrs, "".join(self._buf)))
            if self._script_attrs.get("type") == "application/ld+json":
                self.jsonld.append("".join(self._buf))
            self._script_attrs = None
            self._capture = None

    def handle_data(self, data: str) -> None:
        if self._capture == "script":
            self._buf.append(data)
            return
        if self._capture == "heading":
            self._buf.append(data)
        if self._in_summary:
            self._faq_q += data
        elif self._details_depth > 0 and data.strip():
            self._faq_a.append(data + " ")


def main() -> int:
    html = HTML_FILE.read_text(encoding="utf-8")
    p = Collector()
    p.feed(html)

    # Title and description lengths (SERP guidance: title <= 60, description 120-160).
    title = p.metas.get("title") or html_lib.unescape(re.search(r"<title>([^<]+)</title>", html).group(1))
    desc = p.metas.get("description", "")
    print(f"title ({len(title)}): {title}")
    print(f"description ({len(desc)}): {desc}")
    check(30 <= len(title) <= 62, f"title length {len(title)} outside 30-62")
    check(120 <= len(desc) <= 160, f"description length {len(desc)} outside 120-160")

    required_meta = [
        "description", "robots", "og:title", "og:description", "og:url", "og:image",
        "og:image:alt", "og:image:width", "og:image:height", "og:type", "twitter:card",
        "twitter:title", "twitter:description", "twitter:image",
    ]
    for key in required_meta:
        check(bool(p.metas.get(key)), f"missing meta {key}")
    canonical = [l.get("href") for l in p.links if l.get("rel") == "canonical"]
    check(len(canonical) == 1, "expected exactly one canonical link")
    check(p.metas.get("og:url") == (canonical[0] if canonical else None), "og:url differs from canonical")

    # Headings: single h1, no level skips.
    h1s = [h for h in p.headings if h[0] == 1]
    check(len(h1s) == 1, f"expected one h1, found {len(h1s)}")
    prev = 1
    for level, text in p.headings:
        check(level <= prev + 1, f"heading level skip to h{level}: {text}")
        prev = level

    # Anchors and assets.
    for href in p.hrefs:
        if href.startswith("#"):
            check(href[1:] in p.ids, f"broken in-page link {href}")
        elif not href.startswith(("https://", "http://", "mailto:")):
            target = (SITE / href.split("#")[0]).resolve()
            check(target.exists(), f"missing linked file {href}")
    for src in p.srcs:
        if not src.startswith(("https://", "http://", "data:")):
            check((SITE / src).exists(), f"missing asset {src}")
    for srcset in p.srcsets:
        for part in srcset.split(","):
            url = part.strip().split(" ")[0]
            check((SITE / url).exists(), f"missing srcset asset {url}")

    for img in p.images:
        check(img.get("alt") is not None, f"img without alt: {img.get('src')}")
        check(bool(img.get("width")) and bool(img.get("height")), f"img without dimensions: {img.get('src')}")

    # JSON-LD
    data = json.loads(p.jsonld[0])
    graph = data["@graph"]
    types = {node["@type"]: node for node in graph}
    for needed in ("WebSite", "SoftwareApplication", "HowTo", "FAQPage"):
        check(needed in types, f"JSON-LD missing {needed}")
    app = types.get("SoftwareApplication", {})
    check(app.get("softwareVersion") == "1.1.0", "SoftwareApplication softwareVersion mismatch")
    faq_schema = types.get("FAQPage", {}).get("mainEntity", [])
    check(len(faq_schema) == len(p.faq), f"FAQ schema has {len(faq_schema)} items, page has {len(p.faq)}")
    for q, (visible_q, visible_a) in zip(faq_schema, p.faq):
        check(q["name"] == visible_q, f"FAQ question mismatch: {q['name']!r} vs {visible_q!r}")
        check(q["acceptedAnswer"]["text"] == visible_a, f"FAQ answer mismatch for: {visible_q!r}")

    # Runtime JavaScript is limited to the Google Analytics tag and consent.js;
    # everything else must be the JSON-LD data block.
    ga_loader = 0
    consent_loader = 0
    ga_inline: list[str] = []
    for attrs, body in p.scripts:
        if attrs.get("type") == "application/ld+json":
            continue
        if attrs.get("src"):
            src = attrs.get("src")
            if src == f"https://www.googletagmanager.com/gtag/js?id={GA_ID}":
                check("async" in attrs, "Google Analytics loader should be async")
                ga_loader += 1
            elif src == "consent.js":
                check("defer" in attrs, "consent.js should be deferred")
                consent_loader += 1
            else:
                check(False, f"unexpected external script: {src}")
        else:
            ga_inline.append(body)
    check(ga_loader == 1, f"expected one Google Analytics loader for {GA_ID}, found {ga_loader}")
    check(consent_loader == 1, f"expected one consent.js loader, found {consent_loader}")
    gtag_body = ga_inline[0] if len(ga_inline) == 1 else ""
    check(GA_ID in gtag_body and "gtag('config'" in gtag_body, "missing or malformed gtag config snippet")
    check("gtag('consent', 'default'" in gtag_body and "analytics_storage: 'denied'" in gtag_body,
          "gtag must default consent to denied for analytics_storage")
    check((SITE / "consent.js").exists(), "consent.js is missing")
    for value in ("granted", "denied"):
        check(f'data-consent="{value}"' in html, f"consent button for {value} missing")
    check("data-consent-open" in html, "footer control to reopen the consent banner missing")
    check(
        bool(re.search(r'<aside\b[^>]*\bid="consent"[^>]*\bhidden\b', html)),
        "consent banner markup missing or not hidden by default",
    )

    # Hidden details text: FAQ answers must not contain tags or markup.
    for visible_q, visible_a in p.faq:
        check(visible_a and not visible_a.startswith("<"), f"empty FAQ answer: {visible_q}")

    # Sitemap and robots.
    ns = {"s": "http://www.sitemaps.org/schemas/sitemap/0.9"}
    tree = ET.parse(SITE / "sitemap.xml")
    urls = [u.findtext("s:loc", namespaces=ns) for u in tree.getroot().findall("s:url", ns)]
    check(len(urls) == 1, f"sitemap should list 1 URL, has {len(urls)}")
    if canonical:
        check(urls and urls[0] == canonical[0], "sitemap URL differs from canonical")
    robots = (SITE / "robots.txt").read_text(encoding="utf-8")
    check("Sitemap:" in robots and canonical and canonical[0].rstrip("/") in robots, "robots.txt sitemap mismatch")

    # Cloudflare Workers static assets reject absolute URLs in _redirects (error 100324),
    # so only relative rules are allowed. www -> apex lives in a zone Redirect Rule.
    redirects = SITE / "_redirects"
    if redirects.exists():
        for line in redirects.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            parts = line.split()
            check(len(parts) == 3 and parts[2] in {"301", "302", "303", "307", "308"}, f"bad _redirects line: {line}")
            if len(parts) == 3:
                check(
                    parts[0].startswith("/") and parts[1].startswith("/"),
                    f"_redirects must use relative URLs only (Cloudflare rejects absolute ones): {line}",
                )
    check("friel37.github.io" not in html, "old GitHub Pages URL still present in index.html")

    if problems:
        print("\nPROBLEMS:")
        for item in problems:
            print(" -", item)
        return 1
    print(f"\nOK — {len(p.headings)} headings, {len(p.faq)} FAQ items, {len(p.hrefs)} links, all checks passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
