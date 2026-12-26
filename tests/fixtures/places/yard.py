"""Make yard.level.glb with Blender itself, by the command of the SDK's chapter on level files.

    blender --background --python yard.py -- yard.level.glb

A gate that a boolean cuts by a hidden box, a chest with a lid under it, linked barrels with a
modifier on them, a house as a collection that stands twice, two lamps, a sun, a camera and
empties.
"""

import math
import sys

import bpy

bpy.ops.wm.read_factory_settings(use_empty=True)
data, scene = bpy.data, bpy.context.scene


def cube(name, at, size):
    bpy.ops.mesh.primitive_cube_add(size=1, location=at)
    own = bpy.context.object
    own.name = own.data.name = name
    own.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    return own


def put(name, held, at, turn=(0, 0, 0)):
    own = data.objects.new(name, held)
    own.location, own.rotation_euler = at, turn
    scene.collection.objects.link(own)
    return own


stone = data.materials.new("Stone")
stone.use_nodes = True
stone.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.4, 0.35, 0.3, 1)

ground = cube("Ground", (0, 0, -0.5), (40, 40, 1))
ground.data.materials.append(stone)
gate = cube("Gate", (0, 0, 2.5), (10, 1, 5))
gate.data.materials.append(stone)
cutter = cube("Cutter", (0, 0, 1.5), (2.6, 3, 3))
cut = gate.modifiers.new("Cut", "BOOLEAN")
cut.object, cut.operation = cutter, "DIFFERENCE"

chest = cube("Chest", (3, -6, 0.25), (0.9, 0.6, 0.5))
chest["gold"], chest["locked"] = 12, True
lid = cube("Lid", (3, -6, 0.55), (0.92, 0.62, 0.1))
lid.parent = chest
lid.matrix_parent_inverse = chest.matrix_world.inverted()

barrel = cube("Barrel", (-3, -6, 0.5), (0.8, 0.8, 1))
barrel.modifiers.new("Round", "BEVEL").width = 0.1
for copy in range(3):
    own = barrel.copy()
    own.location = (-3 - copy * 2, -8, 0.5)
    scene.collection.objects.link(own)

house = data.collections.new("House")
scene.collection.children.link(house)
walls = cube("Walls", (0, 0, 1.5), (4, 4, 3))
for held in list(walls.users_collection):
    held.objects.unlink(walls)
house.objects.link(walls)
walls.modifiers.new("Round", "BEVEL").width = 0.2
for x in (-12, 12):
    own = put("Plot", None, (x, -10, 0))
    own.instance_type, own.instance_collection = "COLLECTION", house
bpy.context.view_layer.layer_collection.children["House"].exclude = True

put("Start", None, (0, 8, 0), (0, 0, math.pi))
guard = put("Guard", None, (2, 5, 0))
guard["prefab"], guard["courage"] = "guard", 0.75

bulb = data.lights.new("Bulb", "POINT")
bulb.energy = 7.3
put("Lantern", bulb, (0, 1.2, 3.4))
spot = data.lights.new("Spot", "SPOT")
spot.energy = 7.3
put("Spot", spot, (0, -6, 4))
put("Sun", data.lights.new("Sun", "SUN"), (0, 0, 9))
put("Overview", data.cameras.new("Overview"), (0, 16, 7), (math.radians(70), 0, math.pi))

# Hidden, as a maker hides what only cuts.
cutter.hide_set(True)

bpy.ops.export_scene.gltf(
    filepath=sys.argv[-1],
    use_visible=True,
    export_extras=True,
    export_cameras=True,
    export_lights=True,
    export_apply=True,
    export_animations=False,
)
