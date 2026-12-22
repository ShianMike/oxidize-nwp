"""Check a built site without making network requests."""
import json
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
    wind = json.loads((root / "wind.json").read_bytes())
    assert set(wind["layers"]) == {"250", "500", "850"}
    for layer in wind["layers"].values():
        assert len(layer["u"]) == len(layer["v"]) == wind["width"] * wind["height"]
    print(f"Verified {len(urls)} pages, {len(models)} grids and {len(wind['layers'])} wind levels.")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
