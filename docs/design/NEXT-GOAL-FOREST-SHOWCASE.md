# Next goal: the forest valley showcase

The owner set this on 5 December 2026, replacing the racer as the next goal:

> "How close are we to being able to deliver a graphical showcase? Maybe something like a misty forest/mountain
> scene with a sunset. So something properly beautiful with high end assets, and then being able to control the
> weather, time of day, etc. It would be great if we could get a little river flowing through the scene with animals
> moving around. Then being able to time lapse, etc. So a proper show case of what our engine can do?"

The [racer](NEXT-GOAL-RACER-GAME.md) stays planned but waits until this showcase is delivered.

## What the owner asked for
- **A properly beautiful scene.** A misty forest in a mountain valley at sunset, built from high-end assets. The bar is
  shipped high-end games, judged as a whole look in the running engine, not item by item.
- **Weather and time of day under the viewer's control.** Clear to overcast, mist and fog, rain, and the sun's path
  from dawn through sunset to night.
- **Time-lapse.** Speed time up so the sun, clouds, mist, light and life visibly move through the day.
- **A small river** flowing through the scene.
- **Animals moving around.** Animals that live in the scene, for example deer at the river and birds in the sky.
- **A showcase of the engine.** It demonstrates what Thrum can do, on its V1 targets (Mac native and Chrome), at the
  display's refresh rate.

## Assets
The owner's direction: "look through /Users/ryannel/Workspace/asset-library we do have some assets at least and not
all are good quality, but it's a place to start. Building up those assets is a good thing to do if we don't have work
that's unblocked. It's worth looking online in places like AI topology sub reddit for the latest techniques on how to
create these assets. I also have a licence with tripo3d we should use along with the obvious blender."

- **The asset library is a starting point, not a quality bar.** It sits outside this repository, at
  `/Users/ryannel/Workspace/asset-library`. It holds Norway spruce and Douglas fir in 42 forms, 28 understory plant
  forms, deadwood, CC0 forest-floor textures, granite boulders and ground cover, with authored wind loops. Its own
  review records that the owner rejected the conifer crowns and that distance transitions are unresolved. Its wildlife
  is coastal and garden (gulls, fish, a cat, robins, sparrows, fireflies); it has no forest mammals. Its factory
  scripts include Poly Haven, Meshy and ez-tree tooling.
- **Tools.** Tripo3D (the owner holds a licence; it has a v3 REST API covering generation, retopology, rigging and
  animation) and Blender (installed, scriptable headless). The owner supplies the Tripo API key; it lives outside the
  repository and is never committed.
- **Asset building is standing fill-in work.** When no engine work is unblocked, builders improve and extend the
  showcase's assets.
- **Licences.** Prefer CC0 sources (Poly Haven, ambientCG) for anything that ships in the repository or a web demo.
  Record each asset's provenance and licence. Keep assets with redistribution limits out of the repository and out of
  public bundles.

## Research starting points
A December 2026 survey, to be checked by the planner against current vendor pages:
- AI generators (Tripo, Rodin, Meshy, Hunyuan3D) suit hero props, rocks, logs and animals. Treat their output as a
  bake source: clean up, retopologise or decimate, unwrap and bake normal maps, in scripted Blender. They are weak at
  scenery-scale vegetation.
- Real-time forests in shipped games rely on procedural or authored trees with LOD chains, octahedral impostors for
  distant trees, vertex-shader wind from baked masks, and careful control of alpha-tested overdraw.
- Tripo's rigging covers quadrupeds and birds with preset clips; expect to author idle, drink and flight motion.

## Engine capabilities it is expected to need
These are expectations for the planner to verify, not a design:
- dense forest rendering with LOD, impostors and wind;
- terrain for a mountain valley, with ground cover;
- mist, fog and volumetric light through trees, on top of the finished atmosphere;
- weather and time-of-day state that drives atmosphere, clouds, water, wetness and lighting together;
- a time-lapse clock;
- a river, using the held rivers and water work;
- skinned, animated animals with simple behaviour;
- an asset pipeline from the library, Tripo3D and Blender into the engine's formats.

## What this changes
- The visual modules held until last (clouds, waters, rivers, puddles) are released, because the showcase needs them.
- MATCH-HOSTING stays held.
- A planner adds the showcase's modules and work packages to Thrum's module list, with reviewed designs before
  building, milestones that each end in something the owner can look at, and the asset fill-in work.
