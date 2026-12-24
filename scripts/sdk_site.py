#!/usr/bin/env python3
"""Build the game maker's book in docs/sdk into one static site folder (GAME-SDK WP97).

  python3 scripts/sdk_site.py --out <folder> [--rockfall <web export>] [--skylark <web export>]

The folder holds each chapter as a page and as the Markdown llms.txt links, the contents page as
index.html, llms.txt and llms-full.txt as tracked, the SDK's rustdoc reference under reference/,
and Rockfall's and Skylark's `thrum export --web` builds under games/, played inside their
chapters. Every link stays inside the folder or goes to another website. A plain static server
hosts it at any path. A game export not given is made here with the checkout's export command.
`./dev check` does not depend on this program.
"""

import argparse
import hashlib
import html
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

import sdk_book
from sdk_release_name import sdk_package_name

ROOT = sdk_book.ROOT
BOOK = sdk_book.BOOK
SUPPORT = ROOT / "scripts" / "sdk_site"
# Each kit game plays in the chapter that teaches what it is made of: Rockfall's ship is the
# first rule's ship, and Skylark is the platformer the levels chapter builds.
GAMES = {
    "rockfall": {
        "chapter": "rules.md", "title": "Rockfall", "folder": ROOT / "examples" / "rockfall",
        "caption": "Rockfall, the kit game this chapter's ship comes from. Steer under the falling rocks "
                   "with A and D or the arrow keys.",
    },
    "skylark": {
        "chapter": "levels.md", "title": "Skylark", "folder": ROOT / "examples" / "skylark",
        "caption": "Skylark, the kit platformer made of the tile levels and character moves this chapter "
                   "teaches. Run with A and D or the arrow keys, jump with Space, and press T to go back "
                   "to the last flag.",
    },
}
REFERENCE = "reference"


# ---------------------------------------------------------------------------
# Markdown, the subset the book is written in: headings, paragraphs, fenced code, tables and
# flat lists, with code spans, links and emphasis inline.


def slug(text, used):
    """GitHub's heading anchor, which the chapters' own links are written against."""
    base = re.sub(r"[^\w\- ]", "", text.lower()).replace(" ", "-")
    name, n = base, 1
    while name in used:
        name = f"{base}-{n}"
        n += 1
    used.add(name)
    return name


def page_link(url):
    """A chapter's Markdown link as the site's page link; others are left as written."""
    if re.match(r"^[a-z][a-z0-9+.-]*:", url) or url.startswith("#"):
        return url
    path, _, fragment = url.partition("#")
    if path == "README.md":
        path = "index.html"
    elif path.endswith(".md") and "/" not in path:
        path = path[:-3] + ".html"
    return path + ("#" + fragment if fragment else "")


def inline(text):
    spans = []

    def keep(fragment):
        spans.append(fragment)
        return f"\x00{len(spans) - 1}\x00"

    text = re.sub(r"(`+)(.+?)\1", lambda m: keep(f"<code>{html.escape(m[2].strip())}</code>"), text)
    text = html.escape(text, quote=False)
    text = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)",
                  lambda m: keep(f'<a href="{html.escape(page_link(html.unescape(m[2])))}">') + m[1] + keep("</a>"),
                  text)
    text = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<em>\1</em>", text)
    text = re.sub(r"(?<![\w])_(?!\s)(.+?)(?<!\s)_(?![\w])", r"<em>\1</em>", text)
    while "\x00" in text:
        text = re.sub(r"\x00(\d+)\x00", lambda m: spans[int(m[1])], text)
    return text


def plain(text):
    """A heading's text as its anchor sees it."""
    return re.sub(r"<[^>]+>", "", html.unescape(inline(text)))


RUST_WORDS = (
    "as async await break const continue crate dyn else enum extern false fn for if impl in let loop "
    "match mod move mut pub ref return self Self static struct super trait true type unsafe use where while"
).split()
TOKENS = {
    "rust": [("comment", r"//[^\n]*"), ("string", r'b?"(?:\\.|[^"\\])*"'), ("meta", r"#!?\[[^\]\n]*\]"),
             ("keyword", r"\b(?:" + "|".join(RUST_WORDS) + r")\b"), ("number", r"\b\d[\d_]*(?:\.\d+)?\b")],
    "wgsl": [("comment", r"//[^\n]*"), ("meta", r"@\w+"),
             ("keyword", r"\b(?:fn|let|var|return|struct|if|else|for)\b"), ("number", r"\b\d+(?:\.\d+)?\b")],
    "sh": [("comment", r"^[ \t]*#[^\n]*"), ("string", r"\"[^\"\n]*\"|'[^'\n]*'"),
           ("keyword", r"^[ \t]*(?:thrum|cargo|cd|curl|xcrun)\b")],
    "toml": [("comment", r"#[^\n]*"), ("string", r'"(?:\\.|[^"\\])*"'), ("meta", r"^\[[^\]\n]*\]")],
    "ron": [("comment", r"//[^\n]*"), ("string", r'"(?:\\.|[^"\\])*"'), ("number", r"\b\d+(?:\.\d+)?\b")],
    "json": [("string", r'"(?:\\.|[^"\\])*"'), ("number", r"\b\d+(?:\.\d+)?\b")],
}


def highlight(code, language):
    rules = TOKENS.get(language)
    if not rules:
        return html.escape(code, quote=False)
    pattern = re.compile("|".join(f"(?P<{name}>{rule})" for name, rule in rules), re.M)
    out, at = [], 0
    for match in pattern.finditer(code):
        out.append(html.escape(code[at:match.start()], quote=False))
        out.append(f'<span class="{match.lastgroup}">{html.escape(match[0], quote=False)}</span>')
        at = match.end()
    out.append(html.escape(code[at:], quote=False))
    return "".join(out)


def cells(row):
    row = row.strip().strip("|")
    return [cell.strip().replace("\\|", "|") for cell in re.split(r"(?<!\\)\|", row)]


def render(markdown):
    """(title, body HTML, [(level, id, text)]) of one chapter."""
    lines = markdown.splitlines()
    out, headings, used, title = [], [], set(), None
    i = 0
    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
            continue
        if fence := re.match(r"^```(\w*)\s*$", line):
            language = fence[1] or "text"
            body = []
            i += 1
            while i < len(lines) and not lines[i].startswith("```"):
                body.append(lines[i])
                i += 1
            i += 1
            out.append(f'<pre><code class="language-{language}">{highlight(chr(10).join(body), language)}'
                       "</code></pre>")
            continue
        if heading := re.match(r"^(#{1,6}) (.+)$", line):
            level, text = len(heading[1]), heading[2].strip()
            if level == 1 and title is None:
                title = plain(text)
                out.append(f"<h1>{inline(text)}</h1>")
            else:
                anchor = slug(plain(text), used)
                headings.append((level, anchor, plain(text)))
                out.append(f'<h{level} id="{anchor}">{inline(text)}'
                           f'<a class="anchor" href="#{anchor}" aria-label="Link to this section">#</a></h{level}>')
            i += 1
            continue
        if line.startswith("|") and i + 1 < len(lines) and re.match(r"^\|[\s:|-]+\|\s*$", lines[i + 1]):
            head = cells(line)
            rows = []
            i += 2
            while i < len(lines) and lines[i].startswith("|"):
                rows.append(cells(lines[i]))
                i += 1
            table = ["<thead><tr>", *(f"<th>{inline(cell)}</th>" for cell in head), "</tr></thead><tbody>"]
            for row in rows:
                table += ["<tr>", *(f"<td>{inline(cell)}</td>" for cell in row), "</tr>"]
            out.append(f'<div class="table"><table>{"".join(table)}</tbody></table></div>')
            continue
        if item := re.match(r"^(- |\* |\d+\. )", line):
            ordered = item[1][0].isdigit()
            items = []
            while i < len(lines) and (start := re.match(r"^(- |\* |\d+\. )(.*)$", lines[i])):
                text = [start[2]]
                i += 1
                while i < len(lines) and re.match(r"^ {2,}\S", lines[i]):
                    text.append(lines[i].strip())
                    i += 1
                items.append(f"<li>{inline(' '.join(text))}</li>")
            tag = "ol" if ordered else "ul"
            out.append(f"<{tag}>{''.join(items)}</{tag}>")
            continue
        paragraph = []
        while i < len(lines) and lines[i].strip() and not re.match(r"^(```|#{1,6} |- |\* |\d+\. |\|)", lines[i]):
            paragraph.append(lines[i].strip())
            i += 1
        if not paragraph:  # a line that only looks like a block start
            paragraph.append(lines[i].strip())
            i += 1
        out.append(f"<p>{inline(' '.join(paragraph))}</p>")
    return title, "\n".join(out), headings


# ---------------------------------------------------------------------------
# Pages


def shell(*, title, file, body, contents, depth=0, previous=None, following=None, extra_head=""):
    up = "../" * depth
    items = []
    for number, (chapter, name, _) in enumerate(contents, 1):
        page = chapter[:-3] + ".html"
        current = ' aria-current="page"' if page == file else ""
        items.append(f'<li><a href="{up}{page}"{current}><span class="number">{number}.</span> '
                     f"{html.escape(name)}</a></li>")
    pager = []
    if previous:
        pager.append(f'<a class="previous" rel="prev" href="{up}{previous[0]}"><span>Previous</span>'
                     f"{html.escape(previous[1])}</a>")
    if following:
        pager.append(f'<a class="next" rel="next" href="{up}{following[0]}"><span>Next</span>'
                     f"{html.escape(following[1])}</a>")
    home = ' aria-current="page"' if file == "index.html" else ""
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{html.escape(title)} · Thrum</title>
<link rel="icon" href="data:,">
<link rel="stylesheet" href="{up}book.css">
<link rel="alternate" type="text/markdown" href="{up}{html.escape(file[:-5] + '.md') if file != 'index.html' else 'llms.txt'}">
{extra_head}<script src="{up}book.js" defer></script>
</head>
<body>
<header class="top">
<button class="menu" type="button" aria-controls="contents" aria-expanded="false">Contents</button>
<a class="brand" href="{up}index.html">Thrum</a>
<span class="subtitle">Make a game with Thrum</span>
<a class="reference-link" href="{up}{REFERENCE}/{sdk_crate()}/index.html">API reference</a>
</header>
<div class="layout">
<nav id="contents" class="contents" aria-label="Chapters">
<a class="home" href="{up}index.html"{home}>Contents</a>
<ol>
{chr(10).join(items)}
</ol>
<ul class="aside">
<li><a href="{up}{REFERENCE}/{sdk_crate()}/index.html">The SDK reference</a></li>
<li><a href="{up}llms.txt">llms.txt</a> · <a href="{up}llms-full.txt">llms-full.txt</a></li>
</ul>
</nav>
<main>
<article>
{body}
</article>
<nav class="pager" aria-label="Previous and next chapters">{"".join(pager)}</nav>
</main>
</div>
</body>
</html>
"""


def game_figure(name):
    game = GAMES[name]
    return f"""<figure class="game" data-game="{name}">
<div class="frame">
<button class="play" type="button" data-src="games/{name}/index.html">
<span class="triangle" aria-hidden="true"></span>Play {html.escape(game['title'])}</button>
</div>
<figcaption>{html.escape(game['caption'])} Click outside the game to scroll with the keyboard again.</figcaption>
</figure>"""


def with_game(body, name):
    """The game goes after the chapter's opening, before its first section."""
    marker = re.search(r"<h2 ", body)
    at = marker.start() if marker else len(body)
    return body[:at] + game_figure(name) + "\n" + body[at:]


def sdk_crate():
    """The name a game gives the SDK, which names its reference folder."""
    return "thrum"


def chapter_pages(out):
    contents = sdk_book.chapters()
    games = {game["chapter"]: name for name, game in GAMES.items()}
    pages = [(file, title) for file, title, _ in contents]
    readme = (BOOK / "README.md").read_text()
    title, body, _ = render(readme)
    first = (pages[0][0][:-3] + ".html", pages[0][1])
    (out / "index.html").write_text(shell(title=title, file="index.html", body=body, contents=contents,
                                          following=first))
    for n, (file, name) in enumerate(pages):
        source = (BOOK / file).read_text()
        shutil.copyfile(BOOK / file, out / file)
        title, body, _ = render(source)
        if file in games:
            body = with_game(body, games[file])
        previous = ("index.html", "Contents") if n == 0 else (pages[n - 1][0][:-3] + ".html", pages[n - 1][1])
        following = (pages[n + 1][0][:-3] + ".html", pages[n + 1][1]) if n + 1 < len(pages) else None
        (out / (file[:-3] + ".html")).write_text(shell(title=title or name, file=file[:-3] + ".html", body=body,
                                                       contents=contents, previous=previous,
                                                       following=following))


# ---------------------------------------------------------------------------
# The reference: the SDK's own rustdoc, with the features the book teaches, and a way back.


def target_directory():
    metadata = subprocess.run(["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
                               "--no-deps"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    return Path(json.loads(metadata)["target_directory"])


def reference(out, log):
    # A target of its own: rustdoc links another crate's items only when that crate's docs sit in
    # the same output folder, so the shared target's other docs would become links out of the site.
    target = target_directory() / "sdk-site"
    docs = target / "doc"
    if docs.exists():
        shutil.rmtree(docs)
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), RUSTDOCFLAGS="")
    # The package that gives the engine a game's name for it: its pages hold every item under `thrum`.
    engine = sdk_package_name()
    command = ["cargo", "doc", "--locked", "--offline", "--no-deps", "-p", "thrum-named",
               "--features", ",".join(f"{engine}/{feature}" for feature in sdk_book.FEATURES)]
    print("$", " ".join(command), file=log, flush=True)
    subprocess.run(command, cwd=ROOT, env=env, check=True, stdout=log, stderr=subprocess.STDOUT)
    shutil.copytree(docs, out / REFERENCE, ignore=shutil.ignore_patterns(".lock", "*.json"))
    # Rustdoc makes no root page with --no-deps; its help and settings pages link one.
    (out / REFERENCE / "index.html").write_text(
        '<!doctype html><meta charset="utf-8"><title>Thrum SDK reference</title>'
        f'<meta http-equiv="refresh" content="0; url={sdk_crate()}/index.html">'
        f'<p><a href="{sdk_crate()}/index.html">The thrum SDK reference</a></p>\n')
    back = '<a class="thrum-book" href="{up}index.html">&#8592; The Thrum book</a>'
    style = ('<style>.thrum-book{display:block;padding:.4rem 1rem;font:600 14px system-ui,sans-serif;'
             'background:#14213d;color:#fff!important;text-decoration:none}</style>')
    unwrapped = []
    for page in sorted((out / REFERENCE).rglob("*.html")):
        if page == out / REFERENCE / "index.html":
            continue
        depth = len(page.relative_to(out).parts) - 1
        text = page.read_text()
        text = text.replace("</head>", style + "</head>", 1)
        text = re.sub(r"(<body[^>]*>)", lambda m: m[1] + back.format(up="../" * depth), text, count=1)
        text, kept = unresolved(text, page)
        unwrapped += kept
        page.write_text(text)
    return unwrapped


def unresolved(text, page):
    """Rustdoc shows dependencies' docs on blanket impls with the intra-doc links they wrote for
    their own crate, such as `super::Span::current()`, which arrive nowhere in this one. Their
    text stays and the dead link goes."""
    dropped = []

    def keep(match):
        link = html.unescape(match[1])
        path = link.split("#", 1)[0]
        if not path or re.match(r"^(https?|mailto|javascript):", link):
            return match[0]
        target = (page.parent / path).resolve()
        if target.is_file() or (target / "index.html").is_file():
            return match[0]
        dropped.append(link)
        return f"<span{match[2]}>{match[3]}</span>"

    def script(match):
        # A trait no documented type implements has no implementors file to load.
        if (page.parent / html.unescape(match[1])).resolve().is_file():
            return match[0]
        dropped.append(html.unescape(match[1]))
        return ""

    text = re.sub(r'<a href="([^"]*)"([^>]*)>(.*?)</a>', keep, text, flags=re.S)
    text = re.sub(r'<script src="([^"]*trait\.impl/[^"]*)"[^>]*></script>', script, text)
    return text, [f"{page.name}: {link}" for link in dropped]


# ---------------------------------------------------------------------------
# The games


def export(name, folder, log):
    """The game's `thrum export --web` build, made by the checkout's entry point to the tool."""
    command = ["cargo", "play", "export", "--web", "--out", str(folder)]
    print("$", " ".join(command), f"(in {GAMES[name]['folder'].relative_to(ROOT)})", file=log, flush=True)
    subprocess.run(command, cwd=GAMES[name]["folder"], check=True, stdout=log, stderr=subprocess.STDOUT)
    return folder


def build(out, exports, log=sys.stderr):
    out = Path(out)
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    for name in ("book.css", "book.js"):
        shutil.copyfile(SUPPORT / name, out / name)
    for name in ("llms.txt", "llms-full.txt"):
        shutil.copyfile(BOOK / name, out / name)
    chapter_pages(out)
    unwrapped = reference(out, log)
    (out.parent / f"{out.name}-unresolved-reference-links.txt").write_text("\n".join(unwrapped) + "\n")
    with tempfile.TemporaryDirectory(prefix="sdk-site-") as scratch:
        for name in GAMES:
            source = exports.get(name) or export(name, Path(scratch) / name, log)
            shutil.copytree(source, out / "games" / name)
    return manifest(out)


def manifest(out):
    files = sorted(path for path in Path(out).rglob("*") if path.is_file())
    return [{"path": path.relative_to(out).as_posix(), "bytes": path.stat().st_size,
             "sha256": hashlib.sha256(path.read_bytes()).hexdigest()} for path in files]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--out", required=True, type=Path)
    for name in GAMES:
        parser.add_argument(f"--{name}", type=Path, help=f"{name}'s web export folder, made here if not given")
    args = parser.parse_args()
    files = build(args.out, {name: getattr(args, name) for name in GAMES})
    print(f"Built the book's site in {args.out}: {len(files)} files, "
          f"{sum(entry['bytes'] for entry in files)} bytes")


if __name__ == "__main__":
    main()
