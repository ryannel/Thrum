# Broadsides is a resource, not a design

Broadsides is an earlier project of the owner's with a Rust sea and Rust volumetric clouds. **The choice:** each Thrum design
starts from what Thrum needs, picks its mechanisms against that, and only then takes from Broadsides what serves them. The
owner's words:

> We can fully reuse anything from broadsides, but it's there as a resource where it's useful, it shouldn't dictate
> design.

> The agent should look at that work from first principles and figure out how to design the best possible
> atmospheric system for the thrum game engine. Maybe that's a flexible set of cloud capabilities built from what we
> did in broadsides, maybe it isn't, but it should start from first principles.

The alternative was a straight port. It would have brought two separate kinds of cloud and a second sky into an engine that
has one of each. [CLOUDS](../../plans/CLOUDS/DESIGN.md), [SEA](../../plans/SEA/DESIGN.md) and
[WATERS](../../plans/WATERS/DESIGN.md) hold what was chosen instead.

## Reuse policy

Broadsides code, shaders and assets may be copied into Thrum and used as they are, wherever they implement a
mechanism the module's design has chosen. The design decides; a file that exists is never a reason to choose a
mechanism. There is no build dependency on Broadsides and it is never modified.

* **Copy as is, where it fits:** maths, kernels, shaders and assets that do what the design states. Record the source commit
  and path of every copied or translated file in the module's provenance file.
* **Licence.** The owner's words of 14 November cover what Broadsides' authors wrote. Material that came into
  Broadsides from elsewhere keeps its own licence, recorded with it, and nothing GPL or share-alike is copied.
* **Hold to Thrum's proof.** Copied code meets Thrum's own tests like any other. A verdict passed in Broadsides, under
  its sky, exposure and reconstruction, is not a verdict here.
* **Write for Thrum** the scheduling, allocation, pass lists and frame data. Thrum already has one owner for each, and
  copied host code would bring a second.

"The owner's words of 14 November" are the quotations above. The provenance files are
`docs/provenance/<MODULE>.md`. No game content is left in the tree: the proving ground's copied cloud shapes were deleted
when one sky took their place ([the record](../../provenance/CLOUDS.md)). The sea and the water copied nothing.
