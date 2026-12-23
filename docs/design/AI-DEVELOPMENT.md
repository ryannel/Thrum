# How agents and people work together

Thrum is built by AI agents and steered by its owner. Agents start cold, forget between sessions and work many at a time, so
the engine must explain itself, answer questions without a window, and catch mistakes before a person has to.
[AGENTS.md](../../AGENTS.md) says how work runs, and [CONTRIBUTING](../../CONTRIBUTING.md) has the commands.

## Put a rule where it cannot be missed

Use the strongest place that fits. Prose is the last resort, because nobody notices when it stops being true.

1. **A type or a refusal.** The wrong thing does not compile, or fails by name with the next step in the message.
2. **A check** that runs before every push: a test, a lint, or the crate boundaries in `.config/architecture.toml`.
3. **A comment beside the code** that says why.
4. **A skill** in `.agents/skills/` for judgement that a check cannot make.
5. **`AGENTS.md`** for the few things every session must know. Every line there is paid for by every session.

## What an agent needs from the engine

A new feature is not finished until an agent can use it without a person watching. The `thrum` tool and its MCP server are
the way in ([its design](../plans/GAME-SDK/DESIGN.md)).

- **Find it.** `thrum describe` lists what the engine can do and how a game reaches it.
- **See inside.** The committed world, the cost of each pass, and why a request got a fallback.
- **Change it quickly.** A save shows in the running scene. An edit that fails leaves the last good picture and says why.
  Nothing stale is ever shown as new. After a change to saving, run
  `python3 scripts/check_starter_live_reload.py <output folder>`: it saves good and bad edits into the starter and checks
  what is drawn.
- **Run it again exactly.** The same inputs give the same ticks, and a marker takes a person and an agent to the same moment
  ([takes and markers](../plans/PLAY-REVIEW/DESIGN.md)).

Messages name the thing, the cause and the next step. Large captures stay on disk and the report links to them.

## Visual review and human steering

Agents judge pictures themselves, so that the owner steers taste and direction and is never a step that work waits for.

- **The bar is a shipped high-end game in motion,** such as the skies of *Red Dead Redemption 2* or the water of *Sea of
  Thieves*. Plausible and steady beats physically exact.
- **Look at the whole first.** Watch the running game at normal speed and ask whether it would pass as the same feature in
  that game. Only then look for faults in the parts. A review that ticks off parts can pass a whole that looks wrong.
- **Somebody else looks too.** Give a reviewer who did not build it the movie and a list of what to look for, and not your
  opinion.
- **A still proves nothing about motion.** Shimmer, swimming and popping need a sequence
  ([how to capture](../CAPTURE.md)).
- **Exact pictures catch accidents, not bad taste.** A deliberate shader change refreshes them in the same landing
  ([the rules](../../CONTRIBUTING.md#exact-image-baselines-and-the-reference-guard)).
- **Claim only the device you looked at.** Label a stand-in as one.

Owner feedback raises or moves the bar while building goes on. Do not stop to wait for a reply to a report.
