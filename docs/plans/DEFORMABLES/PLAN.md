# DEFORMABLES plan

Ropes, cloth and soft bodies that deform, meet the level and the bodies round them, and pull back on what
they are tied to.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md), whose label each work package below carries

Before any work package, read [Mechanisms](DESIGN.md#mechanisms) and [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff).

## Open for the user

- Assumption: a deformable that a rule reads is stepped in the tick in the rules profile, and one that no rule reads (a cape, a banner, hair) is advanced between ticks and may be thinned or dropped by a quality setting.
- Assumption: the only change of shape by cutting is a rope cut at a point a rule names. Cloth does not tear.
- Assumption: rigid bodies receive reactions from authoritative pins and contacts one tick after the particle solve that produced them, including rope tension.

## WP1 A pinned strand, a hanging patch and a squeezed block hold their shape against fixed obstacles, the same on the Mac, in Chrome and on the iPhone simulator

Brief label H18. `DYNAMICS-3D` is not needed: the obstacles are `SIM-3D`'s fixed collision. `examples/walk-3d` and `scripts/sim3d_conformance.py` show a 3D rule package stepped on the three targets, and the conformance command here follows it. The table of errors by sub-step count is what the default is chosen from, so run it before fixing the default the other claims use.

## WP2 A load hangs from a rope over a support, and the rope is cut

H19 uses [the suspended load](DESIGN.md#the-suspended-load-h19). `DYNAMICS-3D` WP8 supplies the limited
hinge for the arm. Its workshop hangs the load from a joint, which would mask a broken rope here.
Keep the load free and use the same inputs for the headless run and the view. WP5 owns the SDK calls.

## WP3 Cloth drapes over a moving body, and a cape follows a character in the wind

H20 uses [the drape and cape](DESIGN.md#drape-and-cape-h20). The small human rig from
[`ANIMATION` WP13](../ANIMATION/DESIGN.md#13-a-native-human-rig-wp13) supplies the pose. Its
`Pose.model` matrices are in model space. The fixture supplies the world transform once. Take the
wind from [`ENVIRONMENT` WP1](../ENVIRONMENT/DESIGN.md#tick-controls-and-consumers), whose transport
stays in world seconds even when the day speeds up. `ANIMATION` WP18 owns the general outfit swap.

## WP4 A soft body is squeezed, dropped and springs back

Brief label H21. After `DEFORMABLES` WP1, `DYNAMICS-3D` WP4.

## WP5 A game ties ropes, pins cloth and sets a soft body's stiffness, and an agent reads the error and the cost

Brief label H22. After `DEFORMABLES` WP2, `DEFORMABLES` WP3, `DEFORMABLES` WP4, `DYNAMICS-3D` WP6.
