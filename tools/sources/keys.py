"""Readable, permanent keys for the sources cited in doc comments.

    keys.code_key("https://github.com/tsoding/markut")                              # tsoding/markut
    keys.video_key("jblow-stream", "2019-06-12", "Color animation editor")          # jblow-stream-2019-06-12-color-animation-editor
    keys.post_key("hn", "2015-10-08", "JAI Primer: A Programming Language", "10352876")
                                                                                    # hn-2015-10-08-jai-primer-programming-language-10352876

A key is the form of a source: `owner/repo` for code (the `/` is what marks it), `<channel>-<date>-<title>` for
a video, `<site>-<date>-<title>-<id>` for a post, `spec-<publisher>-<document>` for a header or format document. The date is the original one (`YYYY-MM-DD`) and is left out only
when none is known. Keys use `a-z`, `0-9`, `-`, `_`, `.` and, in code keys, one `/`; they never hold a space, a comma or a bracket,
so `[@key, location]` stays easy to parse.

A key is given once. `assign` keeps every key already in the id-to-key map, so a source never changes its key, and gives
a new source the first form that no other source uses, adding a short suffix from its id when two sources would
share one.
"""
from __future__ import annotations

import re
import unicodedata
from urllib.parse import urlparse

# Key prefixes of posts, by the extractor's source name. A video's channel slug is never one of these.
POST_SITES = {
    "reddit-r-jai": "reddit",
    "hacker-news": "hn",
    "x-jblow": "x",
    "x-posts": "x",
    "handmade-network": "handmade",
    "gists": "gist",
    "x-posts": "x-posts",
    "corpus-commits": "corpus-commits",
}
# the first word of a post key, which is how `kind_of` tells a post from a video
SITE_PREFIXES = frozenset(site.split("-")[0] for site in POST_SITES.values())
# Keys of published headers and format documents (`specs.py`): `spec-macos-sdk-mach-o-loader-h`.
SPEC_PREFIX = "spec-"

CHANNELS = {
    "unofficial jonathan blow stream archive": "jblow-stream",
    "jonathan blow": "jblow",
    "jonathan blow clips": "jblow-clips",
    "j_blow": "jblow-alt",
}
STOPWORDS = frozenset("a an the of for to in on and or is at with beta official unofficial oracle".split())
TITLE_WORDS = 6
CHANNEL_WORDS = 3
MAX_TITLE = 48


def slug(text: str, words: int = TITLE_WORDS, limit: int = MAX_TITLE, skip: frozenset = STOPWORDS) -> str:
    """Lowercase ASCII words joined by `-`: at most `words` words and `limit` characters, cut between words.
    Stop words are dropped unless nothing else is left."""
    folded = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode()
    found = re.findall(r"[a-z0-9]+", re.sub(r"['\u2019]", "", folded.lower()))
    kept = [w for w in found if w not in skip] or found
    out: list[str] = []
    for word in kept[:words]:
        if len("-".join(out + [word])) > limit and out:
            break
        out.append(word[:limit])
    return "-".join(out)


def code_key(url: str) -> str:
    """`owner/repo` of a repository URL, lowercase like the source ids of `catalogue.py`."""
    path = urlparse(url.strip()).path.strip("/")
    if path.endswith(".git"):
        path = path[:-4]
    return path.lower()


def channel_slug(author: str, category: str = "") -> str:
    """The channel part of a video key: the author's known short name, else the first words of the name, else
    the folder the claims came from."""
    name = " ".join((author or "").split())
    if name.lower() in CHANNELS:
        return CHANNELS[name.lower()]
    # "Jonathan Blow Jonathan Blow" is one name written twice.
    half = len(name.split()) // 2
    if half and name.split()[:half] == name.split()[half:]:
        name = " ".join(name.split()[:half])
        if name.lower() in CHANNELS:
            return CHANNELS[name.lower()]
    found = slug(name, words=CHANNEL_WORDS, limit=24, skip=frozenset()) or slug(category, words=CHANNEL_WORDS, limit=24, skip=frozenset())
    found = found or "video"
    return f"v-{found}" if found.split("-")[0] in SITE_PREFIXES else found


def title_without_decoration(title: str) -> str:
    """A video title without `[live 2025-02-02]` style tags and a trailing `| Site` part."""
    title = re.sub(r"\[[^\]]*\]|\([^)]*\bpart\b[^)]*\)", " ", title)
    return title.split(" | ")[0]


def dated(prefix: str, date: str, name: str) -> str:
    """`prefix-date-name`, leaving out an unknown date and an empty name."""
    return "-".join(part for part in (prefix, date if re.fullmatch(r"\d{4}-\d{2}-\d{2}", date or "") else "", name) if part)


def video_key(channel: str, date: str, title: str) -> str:
    return dated(channel, date, slug(title_without_decoration(title)))


def post_key(site: str, date: str, title: str, ident: str) -> str:
    """`site-date-title-id`; the id (the extractor's item or comment id, in key characters) makes a post's key unique
    among the many that share a title."""
    return dated(site, date, "-".join(p for p in (slug(title), slug(ident, words=2, limit=40, skip=frozenset())) if p))


def unique(candidate: str, ident: str, taken: set[str]) -> str:
    """`candidate` unless another source holds it, else `candidate` with a suffix from `ident`, else with a counter."""
    if candidate not in taken:
        return candidate
    tail = re.sub(r"[^a-z0-9]", "", ident.lower())[:11] or "x"
    option = f"{candidate}-{tail}"
    n = 2
    while option in taken:
        option = f"{candidate}-{tail}-{n}"
        n += 1
    return option


def assign(existing: dict[str, str], wanted: dict[str, str]) -> dict[str, str]:
    """`existing` (source id to key) plus a key for each id of `wanted` (id to the form it would like) that is not in
    it, in sorted id order. A key already given never changes, and no two sources share a key."""
    keys = dict(existing)
    taken = set(keys.values())
    for sid in sorted(set(wanted) - set(keys)):
        keys[sid] = unique(wanted[sid], sid.rsplit("@", 1)[-1] if "@" in sid else sid.split(":", 1)[-1], taken)
        taken.add(keys[sid])
    return keys


def kind_of(key: str) -> str:
    """`spec`, `code`, `post` or `video`, from the form of the key."""
    if key.startswith(SPEC_PREFIX):
        return "spec"
    if "/" in key:
        return "code"
    return "post" if key.split("-", 1)[0] in SITE_PREFIXES else "video"
