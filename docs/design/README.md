# Engine design

Start with [the vision](../plans/VISION.md), [the roadmap](../plans/ROADMAP.md) and
[where things live](../plans/ARCHITECTURE.md). Each module's reasons are in `docs/plans/<MODULE>/DESIGN.md`. This folder
holds what belongs to no single module. Where a page and the code disagree, the code is right: correct the page.

- **[Contracts](CONTRACTS.md)** are the rules shared between crates. Read the one you are about to touch.
- **[The performance policy](AI-PERFORMANCE.md)** says when to spend effort on speed, and how to prove a gain.
- **[How agents and people work together](AI-DEVELOPMENT.md)** says where guidance belongs and who judges a picture.
- **[The maturity ledger](maturity.json)** says what each capability has proved. [Its rules](MATURITY.md) say how to read
  and edit it.

## Decisions

A choice has a page here only if somebody could undo it by accident and pay for it.

- **[Use the hardware each device has](decisions/HARDWARE-NATIVE-ENGINE.md)**, and keep one path that runs everywhere.
- **[Light first, then reconstruction, then the camera](decisions/LIGHTING-AND-CAMERA.md).**
- **[The world is stored in Thrum's own columns](decisions/WORLD-STORAGE.md)**, not in an ECS library.
- **[Broadsides is a resource, not a design](decisions/SEA-AND-CLOUD-PORT.md)**, and what may be copied from it.
