# Engine design

Start with [the vision](../plans/VISION.md), [the roadmap](../plans/ROADMAP.md) and
[where things live](../plans/ARCHITECTURE.md). Each module's reasons are in `../plans/<MODULE>/DESIGN.md`. Where a document
here disagrees with a module's design, the module's design wins, and where either disagrees with the code, correct it.

- **[Contracts](CONTRACTS.md)** hold the rules shared between crates. They lean on five early specifications, which are still
  right about formats and equations and out of date about plans: [the baseline](BASELINE-SPEC.md),
  [files and storage](FOUNDATION-SPEC.md), [materials and light](RENDER-SPEC.md),
  [play and environment](PLAY-ENVIRONMENT-SPEC.md) and [the network](NETWORK-SPEC.md).
- **[The maturity ledger](maturity.json)** has one row for each capability, and [its rules](MATURITY.md) say how to read it.
- **[Performance policy](AI-PERFORMANCE.md)** and [its reasons](decisions/PERFORMANCE-PHILOSOPHY-2026-11-06.md) say when to
  spend effort on speed. [The hardware-native decision](decisions/HARDWARE-NATIVE-ENGINE.md) says how a device-specific path
  earns its place.
- **[How agents and people work together](AI-DEVELOPMENT.md)** covers tools, visual review and the owner's steering.
- **[Accepted decisions](decisions/)** record a choice, its alternatives and its reason. The ones that shape the picture most
  are [lighting and camera](decisions/LIGHTING-AND-CAMERA.md) and
  [the sea and cloud port](decisions/SEA-AND-CLOUD-PORT.md).

The programme that preceded the build, its reviews and research, and the module plans and logs that ran until 23 December
2026 are in Git history. `git log --all --full-history -- docs/design/research` finds them.
