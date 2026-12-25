# Documentation

**Making a game?** Read [the book](sdk/README.md). `thrum docs` prints it, and you need nothing else here. An agent starts
with [looking into a running game](sdk/agent.md).

**Changing the engine?** Read [AGENTS.md](../AGENTS.md), take an item from [the roadmap](plans/ROADMAP.md), and find its
crate and its design in [where things live](plans/ARCHITECTURE.md). Each `plans/<MODULE>/DESIGN.md` says why that part is
built as it is. [The glossary](plans/GLOSSARY.md) fixes the words.

**Judging the engine?** [The vision](plans/VISION.md) says what it is for, and
[the maturity ledger](design/maturity.json) what each capability has proved ([how to read it](design/MATURITY.md)).

## Use one engine crate directly

For an engine scene, a tool or a test. A game reaches all of this through the SDK.

| To | Read |
|---|---|
| Write a scene against the engine's own crates | [Engine scenes](ENGINE-SCENES.md) |
| Add GPU work to a frame, or a second camera | [Scene effects](EFFECTS.md) |
| Turn ray tracing on, and check that it is | [Ray tracing](RAY-TRACING.md) |
| Draw sprites, and cook their sheets | [Sprite scenes](SPRITE-SCENES.md), [sprite sheets](SPRITE-SHEETS.md) |
| Draw an interface with your own font | [The interface](GAME-INTERFACE.md) |
| Play sound, echoes and layered music | [Sound](SOUND.md) |
| Write rules that agree on every device | [Portable rules](SIM2D-RULES.md) |
| Draw a sea, a lake or a river, and rain with its puddles | [Water](WATER.md), [rain](RAIN.md) |
| Read or drive a running scene as `thrum mcp` does | [The dev link](DEV-LINK.md) |
| Put rules in an online match | [Sessions](SESSION.md), over [message links](TRANSPORT.md) |

## Show it, prove it, ship it

| To | Read |
|---|---|
| Take a picture or a film, or open a window with nobody there | [Capture](CAPTURE.md) |
| Find out which of two builds draws faster | [Paired timing](PAIRED-TIMING.md) |
| Know where a file goes and when to delete it | [Where files go](ASSET-LIFECYCLE.md) |
| Get or make art and sound | [The book's chapter](sdk/art.md), and [what the AI tools can do](asset-tools/README.md) at more length |
| Put an engine scene on a website | [The release page](RELEASE-PAGE.md) |
| Run the match service for a game | [Match hosting](MATCH-HOSTING.md) |
| Change a rule that crates share, or a past decision | [Engine design](design/README.md) |

`python3 scripts/sdk_site.py --out <folder>` builds the book as a static website, and
`python3 scripts/sdk_site_proof.py site` plays it in Chrome. Publishing it is the owner's step.
