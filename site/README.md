# Thrum's website

The pages at https://thrum-engine.github.io: a first page, games to play, the book and what Thrum can't do yet. It is
plain files, made by Python's own library, and it loads nothing from another site.

```sh
python3 site/games.py     # export the games that are missing. The first one builds the engine
python3 site/build.py     # write the whole site into target/site and follow every link in it
python3 site/serve.py     # serve that folder at http://localhost:8000 as GitHub Pages would
```

`site/build.py --some` leaves out games that are not exported, for work on the pages.

| To change | Edit |
|---|---|
| The sentence, the commands, whether Thrum is out, the licence, the repository's address | [facts.toml](facts.toml), and nothing else |
| Which games there are, and what is said of them | [games.toml](games.toml) |
| The first page, the limits, the credits | [pages/](pages) |
| How it looks | [style.css](style.css) |
| The book | [docs/sdk](../docs/sdk/README.md). The site shows the same Markdown |

**A picture and a film** of a game come from one command, which plays [its script](shots) without a window:

```sh
python3 site/pictures.py shoot rollaway site/games/marble
```

The three games that have repositories of their own are looked for beside this one, in `../thrum-projects/thrum-demos`, or
where `python3 site/games.py --demos` says.

`node site/look.mjs play tmp/site rollaway` presses Play as a visitor does, plays for some seconds and says how much came
over the line and how long a picture took. `node site/look.mjs pages tmp/site/show` takes every page at four widths, light and dark. Both
fail on an error in a page and on any request that leaves the site, and both draw, so ask for a turn first:
`python3 scripts/device_lock.py gpu chrome -- node site/look.mjs …`.

## Put it online

An organisation's own address belongs to a repository of that name, so the site goes out from
`thrum-engine/thrum-engine.github.io`, which holds nothing but the workflow. It has never run. To switch it on:

1. In the engine's repository, make a release called `site-games` and give it the file that
   `python3 site/games.py --pack games.tar` writes. The games are too large for Git and need a Mac to build.
2. Create the public repository `thrum-engine.github.io` with [pages.yml](pages.yml) as `.github/workflows/pages.yml`, and
   under Settings, Pages, choose *GitHub Actions* as the source.
3. Under Settings, Secrets and variables, Actions, Variables, add `PUBLISH` with the value `yes`. Then press *Run workflow*
   under Actions.

The workflow hands the folder over as an artifact, which adds nothing to any history. GitHub takes a site of 1 GB, no file
of 100 MB, and 100 GB of traffic a month before it writes a polite letter. The build stops at the first two.
