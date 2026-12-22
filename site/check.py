"""Check a built site without making network requests."""
import base64
import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urljoin, urlsplit
from xml.etree import ElementTree as ET


class Page(HTMLParser):
    def __init__(self, source):
        super().__init__()
        self.hrefs = []
        self.canonicals = []
        self.descriptions = []
        self.title = ""
        self.h1 = 0
        self.in_title = False
        self.feed(source)
        self.close()

    def handle_starttag(self, tag, attrs):
        fields = dict(attrs)
        if tag == "title":
            self.in_title = True
        if tag == "h1":
            self.h1 += 1
        if tag == "link" and fields.get("rel") == "canonical":
            self.canonicals.append(fields["href"])
        if tag == "meta" and fields.get("name") == "description":
            self.descriptions.append(fields["content"])
        for key in ("href", "src"):
            if key in fields:
                self.hrefs.append(fields[key])

    def handle_endtag(self, tag):
        if tag == "title":
            self.in_title = False

    def handle_data(self, data):
        if self.in_title:
            self.title += data


def check_install(home):
    source = Path(__file__).resolve().parent / "npm"
    manifest = json.loads((source / "package.json").read_bytes())
    assert manifest["name"] == "oxinwp" and manifest["bin"] == {"oxinwp": "cli.cjs"}
    assert manifest["publishConfig"]["access"] == "public" and not manifest.get("private")
    assert not manifest.get("dependencies") and not manifest.get("scripts")
    assert (source / "cli.cjs").read_bytes().startswith(b"#!/usr/bin/env node\n")
    version = manifest["version"]
    repo = "https://github.com/ShianMike/oxidize-nwp"
    assert manifest["repository"]["url"] == f"git+{repo}.git"
    assert '>npm i -g oxinwp</code>' in home and ".tgz" not in home
    assert 'data-target="install-command"' in home
    assert f"npm i -g oxinwp@{version}" in home
    commands = {
        "npm": "npm i -g oxinwp",
        "npx": "npx oxinwp",
        "cargo": f"cargo install --git {repo} --tag v{version} --locked oxinwp",
    }
    for method, command in commands.items():
        assert f'data-method="{method}"' in home and f'data-install="{command}"' in home
    assert set(manifest["artifacts"]) == {"win32-x64", "linux-x64", "darwin-arm64"}
    for artifact in manifest["artifacts"].values():
        for key in ("archive", "binary"):
            assert re.fullmatch("[a-f0-9]{64}", artifact[key])


def check(root):
    models = json.loads((root / "models.json").read_bytes())
    base = Page((root / "index.html").read_text(encoding="utf-8")).canonicals[0]
    urls = [x.text for x in ET.parse(root / "sitemap.xml").iterfind(".//{*}loc")]
    expected = {base + f'models/{m["id"]}/' for m in models}
    assert len(expected) == len(models) > 0
    assert set(urls) == expected | {base, base + "models/"} and len(urls) == len(expected) + 2
    assert f"Sitemap: {base}sitemap.xml" in (root / "robots.txt").read_text(encoding="utf-8")
    assert base + "models.json" in (root / "llms.txt").read_text(encoding="utf-8")
    titles, descriptions = set(), set()
    for url in urls:
        file = root / urlsplit(url).path.lstrip("/") / "index.html"
        page = Page(file.read_text(encoding="utf-8"))
        assert page.h1 == 1 and page.canonicals == [url], file
        assert page.title and page.title not in titles, file
        titles.add(page.title)
        assert len(page.descriptions) == 1 and page.descriptions[0], file
        assert page.descriptions[0] not in descriptions, file
        descriptions.add(page.descriptions[0])
        links = {urljoin(url, href) for href in page.hrefs}
        if url == base + "models/":
            assert expected <= links, expected - links
        for link in links:
            if urlsplit(link).netloc != urlsplit(base).netloc:
                continue
            dest = root / urlsplit(link).path.lstrip("/")
            if dest.is_dir():
                dest = dest / "index.html"
            assert dest.is_file(), (file, link)
    home = (root / "index.html").read_text(encoding="utf-8")
    check_install(home)
    for key in ("setup", "integration"):
        assert home.count(f'data-target="{key}"') == 2
        assert home.count(f'<code id="{key}">') == 1
    assert "SHA256SUMS" in home and base + "llms.txt" in home
    assert ET.parse(root / "bars.svg").getroot().tag == "{http://www.w3.org/2000/svg}svg"
    wind = json.loads((root / "wind.json").read_bytes())
    assert wind["model"] == "gfs" and wind["run"] == "2025-01-01T00:00:00Z"
    assert wind["hour"] == 0 and wind["pressureHpa"] == 250
    for field, height, width in (("land", 361, 90), ("u", 91, 180), ("v", 91, 180)):
        rows = [base64.b64decode(row, validate=True) for row in wind[field]]
        assert len(rows) == height and all(len(row) == width for row in rows), field
        wind[field] = rows
    # Cross-check the Greenwich origin, bit order and component signs at
    # 38 N, 98 W (Kansas) and check an ocean cell at 0 N, 144 W.
    assert wind["land"][104][65] & (1 << 4)
    assert not wind["land"][180][54] & 1
    assert (wind["u"][26][131] - 128, wind["v"][26][131] - 128) == (58, -2)
    print(f"Verified {len(urls)} pages, {len(models)} grids and the global GFS animation data.")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
