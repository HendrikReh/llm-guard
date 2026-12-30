"""Crawl the built demo, Zensical pages and rustdoc as a project site, offline."""
from html.parser import HTMLParser
import json
from pathlib import Path
import re
from urllib.parse import unquote, urljoin, urlsplit

SITE = Path(__file__).resolve().parents[1] / "dist"
BASE = "https://hendrikreh.github.io/llm-guard/"


class Page(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.ids = set()
        self.urls = []
        self.feed(path.read_text(encoding="utf-8"))
        self.close()

    def handle_starttag(self, tag, attrs):
        for key, value in attrs:
            if key == "id":
                self.ids.add(value)
            if value and key in ("href", "src", "srcset"):
                if key == "srcset":
                    self.urls.extend(item.split()[0] for item in value.split(","))
                else:
                    self.urls.append(value)


def check():
    pages = {p.relative_to(SITE): Page(p) for p in SITE.rglob("*.html")}
    failures = set()
    links = 0

    def verify(source, ref):
        nonlocal links
        url = urlsplit(urljoin(BASE + source.as_posix(), ref))
        if url.netloc != urlsplit(BASE).netloc or url.scheme not in ("http", "https"):
            return
        links += 1
        prefix = urlsplit(BASE).path
        if not url.path.startswith(prefix):
            failures.add((str(source), ref, "escaped project prefix"))
            return
        path = Path(unquote(url.path[len(prefix):]))
        if (SITE / path).is_dir():
            path /= "index.html"
        fragment = unquote(url.fragment)
        if ".." in path.parts or path.is_absolute() or not (SITE / path).is_file():
            failures.add((str(source), ref, "missing file"))
        elif fragment and path in pages and fragment not in pages[path].ids and url.fragment not in pages[path].ids:
            # Rustdoc source links use inclusive numeric ranges.
            if path.parts[:2] == ("api", "src") and re.fullmatch(r"\d+-\d+", fragment):
                if all(n in pages[path].ids for n in fragment.split("-")):
                    return
            failures.add((str(source), ref, "missing fragment"))

    for name in ("index.html", "api/index.html", "docs/index.html",
                 "api/llm_guard_core/index.html", "api/llm_guard_credentials/index.html",
                 "api/llm_guard_providers/index.html"):
        verify(Path("index.html"), name)
    for source, page in pages.items():
        for ref in page.urls:
            verify(source, ref)

    search = json.loads((SITE / "docs/search.json").read_text(encoding="utf-8"))
    indexed = {item["location"].split("#")[0] for item in search["items"]}
    for item in search["items"]:
        verify(Path("docs/index.html"), item["location"] or "./")
    for path in pages:
        if path.parts[0] == "docs" and path.name == "index.html":
            location = path.relative_to("docs").as_posix().removesuffix("index.html")
            if location not in indexed:
                failures.add((str(path), location, "missing search entry"))
    if failures:
        for failure in sorted(failures)[:25]:
            print(*failure)
        raise SystemExit(f"{len(failures)} invalid local links or search entries")
    print(f"Verified {len(pages)} pages, {links} local references and {len(indexed)} searchable guides.")


if __name__ == "__main__":
    check()
