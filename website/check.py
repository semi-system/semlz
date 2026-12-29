"""Looks through the site that Jekyll has built: check.py BUILT_FOLDER"""

import re
import sys
from html.parser import HTMLParser
from pathlib import Path

CONFIG = (Path(__file__).resolve().parent / "_config.yml").read_text(encoding="utf-8")
SITE = re.search(r"^url: (\S+)", CONFIG, re.M)[1] + re.search(r'^baseurl: "?([^"\n]*)', CONFIG, re.M)[1]


class Page(HTMLParser):
    def __init__(self, text):
        super().__init__()
        self.tags = []
        self.feed(text)

    def handle_starttag(self, tag, attributes):
        self.tags.append((tag, dict(attributes)))

    def all(self, tag, **wanted):
        return [has for name, has in self.tags if name == tag and all(has.get(key) == value for key, value in wanted.items())]


def alternates(page):
    return {link["hreflang"]: link["href"] for link in page.all("link", rel="alternate") if "hreflang" in link}


def problems(folder):
    texts = {file: file.read_text(encoding="utf-8") for file in sorted(folder.rglob("*.html"))}
    pages = {file: Page(text) for file, text in texts.items()}
    places = {SITE + "/" + file.relative_to(folder).as_posix().removesuffix("index.html"): file for file in pages}
    for address, file in places.items():
        page, text, name = pages[file], texts[file], file.relative_to(folder)
        title = re.search("<title>(.*?)</title>", text)[1]
        if not 10 < len(title) <= 65:
            yield f"{name}: the title has {len(title)} characters"
        description = page.all("meta", name="description")[0]["content"]
        if not 50 < len(description) <= 160:
            yield f"{name}: the description has {len(description)} characters"
        if len(page.all("h1")) != 1:
            yield f"{name}: not one h1"
        if page.all("link", rel="canonical")[0]["href"] != address:
            yield f"{name}: is said to be at {page.all('link', rel='canonical')[0]['href']}"
        others = alternates(page)
        if set(others) != {"vi", "en"} or any(address not in alternates(pages[places[there]]).values() for there in others.values() if there in places):
            yield f"{name}: both languages have to name each other"
        if not re.search("không chính thức|unofficial", text.split("<main", 1)[1]):
            yield f"{name}: does not say that it is unofficial"
        for tag, key in (("a", "href"), ("img", "src"), ("link", "href")):
            for has in page.all(tag):
                target = has[key].split("#")[0]
                if target.startswith(SITE + "/"):
                    target = target.removeprefix(SITE)
                if tag == "img" and "//" in target:
                    yield f"{name}: loads {target}"
                if target.startswith("/"):
                    place = folder / target.lstrip("/")
                    if not (place / "index.html" if place.is_dir() else place).is_file():
                        yield f"{name}: nothing is at {has[key]}"
                elif target and not target.startswith("https://"):
                    yield f"{name}: {has[key]} is no whole address"
        # A figure that is not in the data leaves nothing, or a zero in every place.
        for cell in re.findall(r"<td>(.*?)</td>", text, re.S):
            words = re.sub(r"<[^>]*>", "", cell).strip()
            if re.match(r"^(0 (MB|ms)|MB|ms|%|)( |$)", words):
                yield f"{name}: a figure is missing in {words!r}"
        for picture in page.all("img"):
            if not {"alt", "width", "height"} <= set(picture):
                yield f"{name}: {picture.get('src')} lacks its size or words"


if __name__ == "__main__":
    found = list(problems(Path(sys.argv[1])))
    print("\n".join(found) or "website: ok")
    sys.exit(bool(found))
