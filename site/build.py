#!/usr/bin/env python3
"""Build Thrum's website into one folder of plain files.

    python3 site/build.py [--out target/site] [--games target/site-games]
    python3 site/games.py                  # exports the games first, where any are missing
    python3 site/serve.py                  # serves the folder as GitHub Pages would

What the site says once is in facts.toml, the showcase in games.toml, the first page's words in pages/first.html and
the book in docs/sdk. Pictures, films and fonts are copied as they are. The games are the folders that
`site/games.py` wrote; one that is missing stops the build and is named. The same input gives the same bytes.
"""
import argparse
import gzip
import html
import json
from pathlib import Path
import re
import shutil
from string import Template
import sys
import tempfile
import tomllib
from urllib.parse import unquote, urlsplit

SITE = Path(__file__).resolve().parent
ROOT = SITE.parent
sys.path.insert(0, str(ROOT / "scripts"))
import sdk_book  # noqa: E402
import sdk_site  # noqa: E402

FACTS = tomllib.loads((SITE / "facts.toml").read_text())
# Where each part of the book begins: its name and its first chapter.
PARTS = [
    ("Start", "install.md"), ("The heart of a game", "sprites.md"), ("Places in 3D", "scenes3d.md"),
    ("People and things that move", "figures.md"), ("Run it, test it, show it", "run.md"),
    ("Light, weather and feel", "effects.md"), ("Look inside with an agent", "tools.md"),
    ("Together", "multiplayer.md"), ("Sound, shipping and the rest", "sound.md"),
]
WIDTHS = (800, 1600)  # Every picture stands beside itself in these widths, as <name>-800.webp.


def read(name):
    return (SITE / name).read_text()


def esc(text):
    return html.escape(str(text), quote=True)


def words(text):
    """A line of ours with `code` in it."""
    return re.sub(r"`([^`]+)`", r"<code>\1</code>", html.escape(text, quote=False))


def megabytes(count):
    size = count / 1e6
    return f"{size:.0f}" if size >= 10 else f"{size:.1f}"


# ---------------------------------------------------------------------------
# The games


def sent(path):
    """The bytes a file costs a visitor: GitHub sends what gains by it as gzip."""
    raw = path.read_bytes()
    return min(len(raw), len(gzip.compress(raw, 6, mtime=0)))


def games(folder, some=False):
    found = tomllib.loads(read("games.toml"))["game"]
    missing = [game["slug"] for game in found if not (folder / game["slug"] / "index.html").is_file()]
    if missing and some:
        print(f"left out: {', '.join(missing)}")
        found = [game for game in found if game["slug"] not in missing]
    elif missing:
        sys.exit(f"{folder} lacks {', '.join(missing)}. Run python3 site/games.py {' '.join(missing)}")
    for game in found:
        here = folder / game["slug"]
        game["files"] = sorted(path for path in here.rglob("*") if path.is_file() and not path.name.startswith("."))
        if game["kind"] == "scene":
            start = scene_start(here)
        else:
            start = [path for path in game["files"] if path.name != "source.zip"]
        game["bytes"] = sum(sent(path) for path in start)
        game["unpacked"] = sum(path.stat().st_size for path in start)
        game["film"] = (SITE / "films" / f"{game['slug']}.mp4").is_file()
    return found


def scene_start(folder):
    """What a release page fetches before its first picture. Its own list of sizes says which files those are."""
    page = json.loads(re.search(r'<script id="release" type="application/json">(.*?)</script>',
                                (folder / "index.html").read_text())[1])
    start = json.loads((folder / page["sizes"]).read_text())["start"]
    return [folder / name for name in start] + [folder / "index.html"]


# ---------------------------------------------------------------------------
# The parts that pages share


def source_link(path):
    return f"{FACTS['repository']}/tree/main/{path}" if path else ""


def shell(*, title, up, body, here="", about="", scripts=(), kind="", head="", top=True):
    links = [("play/", "Play", "play"), ("book/", "Book", "book"), ("limits/", "Limits", "limits"),
             (FACTS["repository"], "Source", "source")]
    nav = "\n".join(
        f'<a href="{esc(url if url.startswith("http") else up + url)}"{" aria-current=page" if name == here else ""}>{text}</a>'
        for url, text, name in links)
    header = f"""<header class="top">
<a class="name" href="{up or './'}">Thrum</a>
{nav}
</header>"""
    loads = "\n".join(f'<script type="module" src="{up}{name}"></script>' for name in scripts)
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>{esc(title)}</title>
<meta name="description" content="{esc(about)}">
<meta name="theme-color" content="#fbfcfc" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#0e1316" media="(prefers-color-scheme: dark)">
<link rel="icon" href="{up}icon.svg" type="image/svg+xml">
<link rel="preload" href="{up}fonts/source-serif-4-latin-wght-normal.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="{up}style.css">
{head}{loads}
</head>
<body{f' class="{kind}"' if kind else ''}>
<a class="skip" href="#main">Skip to the page</a>
{header if top else ''}
{body.replace('%TOP%', header)}
<footer>
<nav aria-label="The rest of the site">
<a href="{up}play/">Play</a> <a href="{up}book/">Book</a> <a href="{up}limits/">Limits</a>
<a href="{up}credits/">Credits</a> <a href="{esc(FACTS['repository'])}">Source</a> <a href="{up}llms.txt">llms.txt</a>
</nav>
<p>{esc(FACTS['licence']['line'])} This site counts nobody and loads nothing from anywhere else.</p>
</footer>
</body>
</html>
"""


def picture(name, up, alt, sizes, eager=False):
    """A picture of ours in the widths it has."""
    wide = [width for width in (*WIDTHS, 2560) if (SITE / "pictures" / f"{name}-{width}.webp").is_file()]
    if not wide:
        sys.exit(f"site/pictures has no {name}-800.webp. site/pictures.py makes the widths from a picture")
    listed = ", ".join(f"{up}pictures/{name}-{width}.webp {width}w" for width in wide)
    how = 'fetchpriority="high"' if eager else 'loading="lazy" decoding="async"'
    return (f'<picture><img src="{up}pictures/{name}-{wide[min(1, len(wide) - 1)]}.webp" srcset="{listed}" sizes="{sizes}" '
            f'width="1600" height="900" alt="{esc(alt)}" {how}></picture>')


def stage(game, up, cover):
    film = f' data-film="{up}films/{game["slug"]}.mp4"' if game["film"] else ""
    return f"""<div class="stage" data-game="{up}games/{game['slug']}/index.html" data-title="{esc(game['title'])}"{film}>
{picture(game['slug'], up, game['picture'], '100vw', eager=True)}
<div class="cover">
{cover}
</div>
</div>
<div class="controls"><button class="whole" type="button">Full screen</button><button class="stop" type="button">Stop</button></div>"""


def play_button(game, text="Play"):
    return (f'<button class="play" type="button"><span>{text} <small>{megabytes(game["bytes"])} MB, unpacks to '
            f'{megabytes(game["unpacked"])}</small></span></button>'
            f'<p class="told" role="status"></p><noscript><p class="told">The game needs JavaScript.</p></noscript>')


def cards(chosen, up, shapes):
    out = []
    for game, shape in zip(chosen, shapes):
        sizes = f"(min-width: 48rem) {90 if shape == 'wide' else 45}vw, 100vw"
        keys = ", ".join(key for key, _ in game["keys"])
        out.append(f"""<li{f' class="{shape}"' if shape else ''}><a href="{up}play/{game['slug']}/">
<span class="shot">{picture(game['slug'], up, game['picture'], sizes)}</span>
<strong>{esc(game['title'])}</strong>
<span class="line">{words(game['line'])}</span>
<span class="size">{megabytes(game['bytes'])} MB. {esc(keys) if keys != 'Nothing' else 'No keys, only watch'}</span>
</a></li>""")
    return f'<ul class="games">\n{chr(10).join(out)}\n</ul>'


# ---------------------------------------------------------------------------
# Pages


def commands():
    lines = "\n".join(f"<b aria-hidden=\"true\">$ </b>{esc(line)}" for line in FACTS["out"]["commands"])
    state = FACTS["out"]["now" if FACTS["out"]["yet"] else "not_yet"]
    return f'<pre><code>{lines}</code></pre>\n<p>{esc(state)}</p>'


def first_page(found):
    by = {game["slug"]: game for game in found}
    hero = found[0]
    page = Template(read("pages/first.html"))
    chosen = [by[slug] for slug in ("evenfall", "long-corridor", "rollaway") if slug in by]
    body = page.substitute(
        stage=stage(hero, "", f"""<h1>{esc(FACTS['sentence'])}</h1>
<div class="act">{play_button(hero, 'Play this evening')}
<a href="play/">Or choose a game</a></div>"""),
        games=cards(chosen, "", ["wide", "", ""]), count=count(len(found)), commands=commands(),
        exchange=read("pages/exchange.html"))
    return shell(title="Thrum, a game engine in Rust", up="", body=body, about=FACTS["sentence"], scripts=["play.js"],
                 top=False)


def count(number):
    return ["none", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"][number]


def showcase(found):
    shapes = ["wide"] + ["", ""] * ((len(found) - 1) // 2) + (["wide"] if len(found) % 2 == 0 else [])
    body = f"""<main id="main" class="part" style="padding-top: 1rem">
<h1 style="font-size: clamp(2rem, 1.4rem + 2vw, 3.2rem); margin: 1rem 0 .4rem">Play something</h1>
<p>All of these run in the page, on your own graphics chip. A game is fetched when you press its button and not before.
They were last checked in {esc(FACTS['checked']['browser'])}. A browser that can’t draw them shows a film.</p>
{cards(found, '../', shapes)}
</main>"""
    return shell(title="Play. Thrum", up="../", body=body, here="play", about="Games made with Thrum, to play in the page.")


def game_page(game, following):
    up = "../../"
    keys = "\n".join(f"<dt>{esc(key)}</dt><dd>{esc(does)}</dd>" for key, does in game["keys"])
    source = (f'<p><a href="{esc(source_link(game["source"]))}">Read its source</a>, in <code>{esc(game["source"])}</code>.</p>'
              if game["source"] else "")
    archive = (f'<p><a href="{up}games/{game["slug"]}/source.zip">Take its source</a>: the Rust, and the scripts that drew its '
               'art and made its sound.</p>' if "demo" in game else "")
    note = f"<p>{esc(game['note'])}</p>" if game.get("note") else ""
    body = f"""<main id="main">
<div>
{stage(game, up, play_button(game))}
</div>
<div class="text">
<div>
<h1>{esc(game['title'])}</h1>
<p>{words(game['line'])}</p>
{note}
{source}{archive}
<p>{megabytes(game['bytes'])} MB come over the line and unpack to {megabytes(game['unpacked'])}. Your browser keeps them for a while.</p>
</div>
<dl class="keys">
{keys}
</dl>
</div>
<p class="next"><a href="../{following['slug']}/">Next: {esc(following['title'])}</a></p>
</main>"""
    return shell(title=f"{game['title']}. Thrum", up=up, body=body, here="play", about=game["line"].replace("`", ""),
                 scripts=["play.js"], kind="game")


def tables(markdown):
    return sdk_site.render(markdown)[1]


def limits_page():
    rendered = sdk_site.render((ROOT / "docs/sdk/not-built.md").read_text())[1]
    asked = len(re.findall(r"<tr><td>", rendered))
    body = Template(read("pages/limits.html")).substitute(rows=asked, numbers=tables(read("pages/numbers.md")))
    return shell(title="What it can’t do yet. Thrum", up="../", body=body, here="limits",
                 about="What Thrum does not have yet, and how fast it is, as measured.")


def credits_page(found):
    rows = "\n".join(f'<tr><td><a href="../play/{game["slug"]}/">{esc(game["title"])}</a></td><td>{esc(game["made"])}</td></tr>'
                     for game in found)
    body = Template(read("pages/credits.html")).substitute(rows=rows, licence=esc(FACTS["licence"]["line"]))
    return shell(title="Credits. Thrum", up="../", body=body, about="Who made what is seen and heard on this site.")


def missing_page():
    base = FACTS["base"]
    body = f"""<main id="main" class="plain">
<h1>There is nothing at this address</h1>
<p>Capitals matter here, so look at them first. Otherwise the <a href="{base}">first page</a>, the
<a href="{base}play/">games</a> and the <a href="{base}book/">book</a> are where they were.</p>
</main>"""
    return shell(title="Not found. Thrum", up=base, body=body)


# ---------------------------------------------------------------------------
# The book


def contents(chapters, current):
    out = []
    begins = {file: name for name, file in PARTS}
    unknown = set(begins) - {file for file, _, _ in chapters}
    if unknown:
        sys.exit(f"site/build.py begins a part of the book with {', '.join(sorted(unknown))}, which is no chapter")
    for file, title, _ in chapters:
        if file in begins:
            out.append(f"{'</ol>' if out else ''}<h2>{esc(begins[file])}</h2><ol>")
        page = file[:-3] + ".html"
        out.append(f'<li><a href="{page}"{" aria-current=page" if file == current else ""}>{sdk_site.inline(title)}</a></li>')
    return f"""<nav class="contents" aria-label="The book">
<div class="search" data-root="">
<input type="search" aria-label="Search the book" placeholder="Search the book" autocomplete="off" spellcheck="false">
<ul class="found" aria-live="polite"></ul>
</div>
<details><summary>All chapters</summary>
{chr(10).join(out)}</ol>
</details>
</nav>"""


def book_page(title, body, chapters, current, pager="", about=""):
    file = current or "llms.txt"
    alternate = f'<link rel="alternate" type="text/markdown" href="{esc(file)}">\n' if current else ""
    page = f"""<div class="book">
{contents(chapters, current)}
<main id="main">
<article>
{body}
</article>
{pager}
</main>
</div>"""
    return shell(title=f"{title}. Thrum", up="../", body=page, here="book", scripts=["book.js"], about=about, head=alternate)


def sections(file, title, markdown):
    """A chapter cut at its headings, for the search: page, anchor, chapter, heading and plain words."""
    body = sdk_site.render(markdown)[1]
    parts = re.split(r'<h([2-6]) id="([^"]*)">(.*?)<a class="anchor".*?</h\1>', body, flags=re.S)
    plain = lambda part: re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", part))).strip()  # noqa: E731
    page = file[:-3] + ".html"
    found = [[page, "", title, title, plain(re.sub(r"<h1>.*?</h1>", "", parts[0]))]]
    for at in range(1, len(parts), 4):
        _, anchor, heading, text = parts[at:at + 4]
        found.append([page, anchor, title, re.sub(r" ([.,:;)?])", r"\1", plain(heading)), plain(text)])
    return found


def book(out):
    chapters = sdk_book.chapters()
    folder = out / "book"
    folder.mkdir()
    index = []
    for at, (file, name, line) in enumerate(chapters):
        source = (sdk_book.BOOK / file).read_text()
        shutil.copyfile(sdk_book.BOOK / file, folder / file)
        title = sdk_site.plain(name)
        body = sdk_site.render(source)[1]
        links = []
        if at:
            links.append(f'<a rel="prev" href="{chapters[at - 1][0][:-3]}.html"><span>Before</span>{sdk_site.inline(chapters[at - 1][1])}</a>')
        if at + 1 < len(chapters):
            links.append(f'<a rel="next" href="{chapters[at + 1][0][:-3]}.html"><span>Next</span>{sdk_site.inline(chapters[at + 1][1])}</a>')
        pager = f'<nav class="pager" aria-label="Chapters beside this one">{"".join(links)}</nav>'
        page = book_page(title, body, chapters, file, pager, sdk_site.plain(line))
        (folder / (file[:-3] + ".html")).write_text(page)
        index += sections(file, title, source)
    readme = sdk_site.render((sdk_book.BOOK / "README.md").read_text())[1]
    (folder / "index.html").write_text(book_page("Make a game with Thrum", readme, chapters, "", about=sdk_book.SUMMARY.split(". ")[0]))
    (folder / "search.json").write_text(json.dumps(index, ensure_ascii=False, separators=(",", ":")))
    # An agent asks for these at the root. There the chapters are one folder down.
    listed = (sdk_book.BOOK / "llms.txt").read_text()
    (out / "llms.txt").write_text(re.sub(r"\]\(([a-z0-9-]+\.(?:md|txt))\)",
                                         lambda link: f"](book/{link[1]})" if link[1].endswith(".md") else link[0], listed))
    shutil.copyfile(sdk_book.BOOK / "llms-full.txt", out / "llms-full.txt")


# ---------------------------------------------------------------------------
# Every link leads somewhere, and nothing is loaded from another site


def check(out):
    base, wrong, anchors, asked = FACTS["base"], [], {}, []
    for page in sorted(out.rglob("*.html")):
        name = page.relative_to(out).as_posix()
        if name.startswith("games/"):
            continue
        text = page.read_text()
        anchors[name] = set(re.findall(r'\bid="([^"]+)"', text))
        for tag, attribute, link in re.findall(r'<(\w+)[^>]*?\b(href|src|srcset|data-game|data-film)="([^"]*)"', text):
            links = [part.split()[0] for part in link.split(",")] if attribute == "srcset" else [link]
            for each in map(html.unescape, links):
                if re.match(r"[a-z]+:", each):
                    if tag not in ("a",):
                        wrong.append(f"{name} loads {each} from another site")
                    continue
                asked.append((name, each))
        # A tag may hold two links, and the pattern above finds only the first.
        for each in re.findall(r'\b(?:srcset|data-film)="([^"]*)"', text):
            asked += [(name, part.split()[0]) for part in each.split(",")]
    files = {path.relative_to(out).as_posix() for path in out.rglob("*") if path.is_file()}
    for name, link in asked:
        parts = urlsplit(link)
        path = unquote(parts.path)
        if path.startswith(base):
            target = path[len(base):]
        else:
            target = (Path("/") / Path(name).parent / path).as_posix() if path else "/" + name
            target = Path(target).resolve().as_posix().lstrip("/") + ("/" if path.endswith("/") else "")
        if target in ("", "/", "./") or target.endswith("/"):
            target = target.strip("./") and target.lstrip("/") or ""
            target += "index.html"
        if target not in files:
            wrong.append(f"{name} links to {link}, and there is no {target}")
        elif parts.fragment and target in anchors and parts.fragment not in anchors[target]:
            wrong.append(f"{name} links to {link}, and {target} has no such place")
    if wrong:
        sys.exit("\n".join(sorted(set(wrong))))
    return len(asked)


def earlier(folder):
    """Whether a folder holds nothing but a site that this wrote."""
    return ((folder / "book/search.json").is_file() and (folder / "llms-full.txt").is_file()
            and not (folder / ".git").exists())


def build(out, exported, some=False):
    """Write the site beside `out` and move it into place whole, over an earlier one and nothing else."""
    out = out.resolve()
    if out.exists() and not (out.is_dir() and (earlier(out) or not any(out.iterdir()))):
        sys.exit(f"{out} already holds something that is not a site this wrote. Choose another folder with --out, or empty it")
    found = games(exported, some)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f".{out.name}-", dir=out.parent) as scratch:
        whole = Path(scratch) / "site"
        whole.mkdir()
        links = write(whole, found, exported)
        if out.exists():
            shutil.rmtree(out)
        whole.rename(out)
    return links


def write(out, found, exported):
    for name in ("style.css", "play.js", "book.js", "icon.svg"):
        shutil.copyfile(SITE / name, out / name)
    for name in ("fonts", "pictures", "films"):
        shutil.copytree(SITE / name, out / name, ignore=shutil.ignore_patterns(".*"))
    for game in found:
        for path in game["files"]:
            to = out / "games" / game["slug"] / path.relative_to(exported / game["slug"])
            to.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, to)
    pages = {"index.html": first_page(found), "play/index.html": showcase(found), "limits/index.html": limits_page(),
             "credits/index.html": credits_page(found), "404.html": missing_page()}
    for at, game in enumerate(found):
        pages[f"play/{game['slug']}/index.html"] = game_page(game, found[(at + 1) % len(found)])
    for name, text in pages.items():
        (out / name).parent.mkdir(parents=True, exist_ok=True)
        (out / name).write_text(text)
    book(out)
    return check(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--out", type=Path, default=ROOT / "target/site")
    parser.add_argument("--games", type=Path, default=ROOT / "target/site-games")
    parser.add_argument("--some", action="store_true", help="leave out the games that are not exported yet")
    args = parser.parse_args()
    links = build(args.out, args.games, args.some)
    files = [path for path in args.out.rglob("*") if path.is_file()]
    size = sum(path.stat().st_size for path in files)
    largest = max(files, key=lambda path: path.stat().st_size)
    if largest.stat().st_size >= 100e6 or size >= 1e9:
        sys.exit(f"GitHub Pages takes no file of 100 MB and no site of 1 GB: {largest.name} has "
                 f"{largest.stat().st_size / 1e6:.0f} MB, and all of it {size / 1e6:.0f}")
    print(f"{args.out}: {len(files)} files, {size / 1e6:.1f} MB, {links} links followed. Now python3 site/serve.py")


if __name__ == "__main__":
    main()
