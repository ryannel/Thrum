# Vision for Thrum

<a id="purpose"></a>
<a id="the-request"></a>
<a id="why"></a>

## The goal

> Thrum is an AI-first, native-first Rust 2D and 3D game engine — built from the ground up for AI discoverability,
> extreme iteration speed, effortless headless game development, shared human–agent collaboration, AAA-calibre visual
> fidelity, and hardware-native performance pushed harder than any human team could build or maintain.

## Why AI-first changes everything

Traditional game engines are designed around human teams clicking through giant visual editors and compromising on
lowest-common-denominator codebases they can afford to maintain. Thrum starts from a fundamentally different premise:

- **Build for AI discoverability and tooling first.** Every interface, capability, world state, diagnostic, and tool is
  designed first so an AI agent can discover it, reason about it, debug it, and operate it effortlessly — with zero
  tribal knowledge and zero GUI bottlenecks.
- **Push harder on performance than any human team could.** Maintaining deeply specialised, hardware-native renderers,
  shaders, and data paths across every platform is prohibitively expensive for humans. AI changes that equation: Thrum
  aims to write, verify, and sustain uncompromising device-native engineering that extracts everything the target
  hardware can give, wherever a game runs.
- **Collapse the distance from idea to fun.** When headless iteration, deep debugging, and massive simulated
  playtesting are effortless for agents — and human and agent always look at the exact same game — creative teams can
  explore more ideas in an hour than traditional workflows try in a week, keeping human attention on taste, craft, and
  *fun*.

## The ambitions

1. **AI discoverability and tooling first.**
   *Self-describing, effortless, headless, zero-friction.*
   The entire lifecycle of making a game — discovering capabilities, authoring, running, inspecting, debugging,
   playtesting, balancing, and shipping — is first-class, headless, and built for AI agents from day one. Nothing
   important is hidden behind a GUI or opaque binary state.

2. **A world-class Game SDK (`thrum`).**
   *Readable, expressive, powerful, intuitive.*
   The [Game SDK](../sdk/README.md) is the front of the product and aims to be the gold standard of Rust game APIs —
   equally natural for AI agents and human developers. Simple games read in a few clear lines; ambitious 2D, 3D, and
   online games scale cleanly without ever leaking engine plumbing or forcing a rewrite.

3. **Extreme iteration speed.**
   *Fast to build, fast to change, fast to get feedback.*
   Creative momentum is sacred. Going from a fresh idea to a running game takes moments; changing rules, scenes,
   shaders, lighting, or assets appears almost instantaneously; and getting real feedback — visually, diagnostically,
   in live play, or across thousands of headless runs — happens at the speed of thought. Nothing slow ever blocks the
   loop.

4. **Performance beyond human-maintained engines.**
   *Uncompromising, hardware-native, silky-smooth everywhere.*
   Push every target GPU and CPU to its real limits through specialised, device-native paths that AI agents can write
   and maintain across platforms — delivering hitch-free, full-refresh performance natively alongside showcase-quality
   WebGPU in the browser, with zero lowest-common-denominator compromises.

5. **Deep debugging and effortless observability.**
   *Exact, immediate, zero guesswork.*
   Give agents and developers instant, rich visibility into everything happening inside a running game — world state,
   physics, lighting, sound, residency, frame cost, and failures — so agents can diagnose issues, verify fixes, and
   catch regressions themselves before ever spending human attention.

<a id="creative-development-after-v1"></a>

6. **Seamless human–agent collaboration.**
   *Shared, fluid, creative.*
   Human designers and their AI agents always look at the exact same game — playing, inspecting, comparing variants,
   and working hand in hand so agents handle the heavy lifting while humans stay focused on vision, taste, and *fun*.

<a id="lighting-without-waiting"></a>

7. **AAA-calibre visual fidelity out of the box.**
   *Atmospheric, cohesive, alive in motion.*
   Deliver breathtaking, living worlds — physical skies, weather, water, clouds, dynamic lighting, global illumination,
   expressive characters, and cinematic camera craft — that rival high-end shipped games both natively and on the web.

<a id="first-class-3d-physics"></a>

8. **Rock-solid 2D and 3D simulation.**
   *Deterministic, physical, trustworthy.*
   First-class 2D and 3D worlds and physics that feel weighty and alive, behave identically across runs and devices,
   scale to massive headless playtesting and balance exploration, and let single-player fidelity lead while online
   multiplayer remains effortlessly additive.

<a id="bringing-the-creation-tools-together"></a>

9. **A thin engine in an open creation ecosystem.**
   *Clean, modular, portable, zero lock-in.*
   Keep Thrum focused and completely self-contained as an engine. Companion AI-native creation tools (characters,
   environments, and reusable asset libraries) live as open-source, engine-agnostic contributions to the wider
   community — usable with Thrum or any other engine, and never a runtime dependency for shipped games.

## Who it is for

- **Designers and AI agents** working hand in hand at extraordinary speed to turn ideas into unforgettable games.
- **Game makers** building 2D, 3D, and online games in clean Rust against a world-class public SDK and shipping
  natively and to the web with zero friction.
- **Players, visitors, and learners** experiencing interactive teaching demos on the web and high-craft games on their
  devices.

<a id="not-part-of-this"></a>

## What Thrum will not become

- **Not a human-first GUI editor with AI bolted on.** Creation flows through clean code, AI-first tooling, open
  creation tools, and shared playable views — never hidden editor state.
- **Not a walled garden.** Games live outside the engine, engine crates hold no game types, creation tools stay open
  and portable, and shipped games never depend on authoring services.
- **Not a lowest-common-denominator compromise.** Portability never holds back native hardware craft.

<a id="where-it-runs"></a>
<a id="how-it-will-be-judged"></a>
<a id="decisions"></a>
<a id="goal-and-exit-rule"></a>
<a id="the-milestones"></a>
<a id="active-gate-order-and-budgets"></a>

---

*Only the owner changes this vision. Active plans, decisions, milestones, verification methods, and progress live in
[the north star](NORTH-STAR.md), [the module list](ARCHITECTURE.md), [ORCHESTRATE.md](../../ORCHESTRATE.md),
[CONTRACTS](../design/CONTRACTS.md), [the maturity ledger](../design/maturity.json), and [the status page](STATUS.md).*
