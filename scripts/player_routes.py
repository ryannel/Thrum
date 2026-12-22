"""Reproducible player journeys. Both hosts apply the same edits to the example's controls."""
from bisect import bisect_right
from math import pi, sin

# Each journey has a reason to move, a decision and a consequence worth looking back at.
# The review clock runs at 60 Hz. The SDK games keep their own simulation clocks.
ORIGINAL = [
    ('yard', 'Out of shelter', 'player.yard', 23, 1,
     'Leave the roof, cross the ruts, wade through both puddles and look back. Ground wetting and drying are accelerated.'),
    ('launch', 'Ride out the shower', 'tower.pair.at1450', 16, 1,
     'Watch for the other launch, pass through its wake and check the water astern in driving rain.'),
    ('ford', 'Find a crossing', 'player.ford', 20, 1,
     'Look upstream, pick a way through a rising river, lose height and climb out. Turn to see what the current carried.'),
    ('break', 'Under the lip', 'player.break', 12, 1,
     'Cut inside a breaking wave, duck under the lip, ride clear and look back through the spray.'),
    ('hollow', 'Down into fog', 'hollow.broken.walk.at47736', 20, 1,
     'Climb out of the hollow at dawn, scan for a path through the trees and descend to the water.'),
    ('door', 'Take cover', 'player.door', 23, 1,
     'Slip past a moving obstacle into a dark room. Crouch, turn to face the sunlight and head back across the yard.'),
    ('trail', 'Stay close', 'player.trail', 27, 1,
     'Follow a two-legged walker, crouch beside them as they stop and follow as they stand and move off.'),
    ('pool', 'Approach the herd', 'player.pool', 28, 1,
     'Approach two deer from the far bank. Lower your eye as one drinks, then follow their reactions and departure.'),
]

_scenes = {shot[0]: shot for shot in ORIGINAL}
SHOTS = [
    ('store', 'Collect a parcel', 'player.store', 23, 1,
     'Dodge a passing load, find the lamp-lit shelf in the storeroom and look back into the sun.'),
    ('bay', 'Clear the loading bay', 'sdk.bay', 26, 1,
     'Push a crate, dodge the falling stack and drive the ball back through the debris before the rocks fall.'),
    ('cargo', 'Knock a load clear', 'player.cargo', 8, 1,
     'Strafe along the ledge, deflect the crate and watch its shadow as the falling load turns.'),
    ('gap', 'Fight through the gap', 'sdk.gap', 12, 1,
     'Follow the fighter through the crowd as each swing opens a path. Keep an eye on the hit count.'),
    ('ember', 'Carry the ember', 'sdk.ember', 16, 1,
     'Follow the runner hopping down the street past lamps, the watch beam and a lightning flash.'),
    ('herd', 'Cross the herd', 'player.herd', 10, 1,
     'Come down alongside one of the moving deer. Keep track of it through the crowd on the way back up.'),
    _scenes['trail'], _scenes['pool'],
    ('bank', 'Follow the rain to shore', 'player.bank', 32, 1,
     'Duck under the roof, step past the wall and head for the lake as the wind turns. Weather advances at 10×.'),
    _scenes['launch'], _scenes['ford'], _scenes['break'],
]
TRANSITION = SHOTS + [_scenes['yard'], _scenes['door']]

# The two air passages carry their own in-engine paths and submitted cloud observations.
GAMES = {'lighting': 'lighting-scene', 'clearing': 'fauna-clearing', 'water': 'water-scene'}


def path(t, *keys):
    """Continuous velocity through waypoints, with a pause at reversals and no overshoot."""
    if t <= keys[0][0]:
        return keys[0][1:]
    if t >= keys[-1][0]:
        return keys[-1][1:]
    i = bisect_right([k[0] for k in keys], t) - 1
    span = keys[i+1][0] - keys[i][0]
    u = (t - keys[i][0]) / span

    def velocity(j, axis):
        if j == 0 or j == len(keys)-1:
            return 0
        a, b, c = keys[j-1:j+2]
        v = (b[axis] - a[axis]) / (b[0] - a[0])
        w = (c[axis] - b[axis]) / (c[0] - b[0])
        return 2*v*w/(v+w) if v*w > 0 else 0

    def sample(axis):
        a, b = keys[i][axis], keys[i+1][axis]
        return (a + (b-a)*u*u*(3-2*u)
                + span*u*(1-u)*((1-u)*velocity(i, axis) - u*velocity(i+1, axis)))
    return tuple(sample(axis) for axis in range(1, len(keys[0])))


def yard(t):
    # The yard's native foot-contact path goes east over the flooded paving for 4.4 s.
    x, z, h, pan, tilt = path(t,
        (0, 8.35, 7.07, 1.57, 153, 10), (1.7, 8.35, 7.03, 1.55, 102, -7),
        (3.4, 8.34, 5.3, 1.53, 117, 3), (6.2, 5.92, 2.25, 1.45, 154, -18),
        (8.5, 3.28, 1.13, 1.25, 170, -19), (9.9, 2.27, 3.05, 1.41, 79, -10),
        (11.4, 2.68, 5.19, 1.39, -22, -9), (12, 3, 5.39, 1.36, -4, -26),
        (13.7, 4.02, 5.42, 1.04, 4, -33), (16.4, 5.64, 5.47, 1.30, 2, -17),
        (18.2, 7.52, 5.4, 1.55, 62, 8), (20.5, 8.25, 5.82, 1.53, 171, -7),
        (23, 8.28, 5.8, 0.81, 172, 4))
    if 12 <= t <= 16.4:
        progress = (t-12)/4.4
        x, z = 3 + 2.64*progress, 5.39 + 0.08*progress
        h -= 0.018 * sin(pi*(t-12)/0.34)**2
    # Change storage time only. Never speed up falling drops, wave motion or the player.
    rain, = path(t, (0, 0), (1.4, 94), (8, 94), (12, 44), (16.4, 25), (18.5, 0))
    return {'camera.island': 27, 'rain.east': x, 'rain.south': z, 'rain.eye': h,
            'camera.pan': pan, 'camera.tilt': tilt, 'sun.elevation': 24, 'sun.azimuth': 62,
            'rain.rate': round(rain), 'rain.walk': int(12 <= t < 16.5),
            'rain.time_scale': 360 if t < 8 else 240 if t >= 19 else 1,
            'rain.drying': 36 if t >= 19 else 0}


def ford(t):
    # Walk drives both the terrain-relative eye and the actual foot-contact source.
    h, pan, tilt = path(t,
        (0, 1.58, 52, 1), (2, 1.48, 23, -12), (4.5, 1.18, -27, -18),
        (7.2, 1.4, 25, 4), (8.4, 1.48, 36, 1), (9.3, 0.43, -5, -12),
        (10.4, 0.55, -29, 16), (12.6, 1.38, -18, 8), (14.7, 1.58, -12, -9),
        (17, 1.54, 2, -5), (19.8, 1.60, 147, 2))
    return {'walk.across': True, 'walk.contact': True, 'walk.flood': True,
            'walk.height': h, 'walk.pan': pan, 'walk.tilt': tilt}


def breaker(t):
    h, pan, tilt, shore = path(t,
        (0, 1.65, 24, -4, 0), (2.5, 1.51, 2, 1, 0.38),
        (4.4, 1.14, -12, 12, 0.22), (5.5, 0.27, -22, 14, -0.22),
        (6.2, 0.39, -8, 6, 0), (7.8, 1.42, 14, 5, 0.64),
        (9, 1.53, 31, -8, 1.58), (11.7, 1.49, 126, -3, 2.05))
    return {'walk.across': True, 'walk.exit': True, 'walk.height': h,
            'walk.pan': pan, 'walk.tilt': tilt, 'walk.shoreward': shore}


def door(t):
    x, y, z, yaw, pitch = path(t,
        (0, -1.35, 1.62, 8, 9, 4), (2.4, -0.48, 1.57, 4.58, 32, 12),
        (4.5, -0.45, 1.57, 0.65, 13, 5), (7.5, 0, 1.63, -5.66, 0, -4),
        (10.1, 0, 1.59, -10.28, -10, 4), (11.6, -0.5, 1.35, -12.64, 25, 8),
        (13.8, -0.65, 0.97, -12.45, 165, -1), (15.4, -0.23, 1.60, -11.33, 176, 5),
        (17.2, 0, 1.59, -8.58, 180, 4), (19.8, 0.05, 1.56, -3.72, 152, 8),
        (23, -1.2, 1.58, 1.7, 115, -8))
    return {'camera.x': x, 'camera.y': y, 'camera.z': z, 'camera.yaw': yaw, 'camera.pitch': pitch,
            'sun.elevation': 23, 'sun.azimuth': 218, 'block.distance': 4.5}


def store(t):
    x, y, z, yaw, pitch = path(t,
        (0, 0.9, 1.63, 8.6, 6, 5), (1.45, 0.58, 1.58, 6.25, 28, 17),
        (2.55, -1.07, 1.57, 4.53, 19, 7), (3.53, -1.505, 1.6, 2.45, 4, 3),
        (4.22, -1.46, 1.65, 1.04, 6, 2),
        (6.6, -0.49, 1.6, -4.13, 6, 4), (8.3, 0, 1.59, -7.52, 0, -2),
        (10, 0, 1.6, -10.26, 2, 8), (11.8, 0.54, 1.51, -11.54, 26, 17),
        (13.5, 0.57, 1.23, -12.33, 47, 1), (14.6, 0.53, 1.22, -12.37, 36, -4),
        (16.7, -0.62, 1.59, -12.28, -75, -16), (18.2, -0.9, 1.6, -12.18, -103, -13),
        (20.1, -0.25, 1.24, -11.76, -170, 12), (21.5, 0, 1.54, -10.52, -180, 7),
        (23, 0, 1.62, -7.76, -163, -4))
    return {'camera.x': x, 'camera.y': y, 'camera.z': z, 'camera.yaw': yaw, 'camera.pitch': pitch,
            'sun.elevation': 19, 'sun.azimuth': 255, 'block.distance': 4.5}


def cargo(t):
    x, y, z, yaw, pitch = path(t,
        (0, 1.78, 21.44, 5.34, -38, 11), (1.45, 1.27, 21.36, 3.78, -38, 9),
        (3.05, 0.14, 21.4, 2.23, -22, 16), (4.55, -0.35, 21.4, 1.46, 6, 22),
        (5.5, 0.04, 21.35, 1.19, 15, 22), (5.75, 0.18, 21.4, 0.89, 15, 9),
        (6.05, 0.34, 21.45, 0.28, 14, 0), (6.43, 0.52, 21.42, -0.48, 16, 11),
        (6.95, 0.69, 21.34, -1.10, 17, 39), (7.5, 0.78, 21.12, -1.16, 17, 55),
        (8, 0.87, 21.2, -1.14, 17, 67))
    return {'camera.x': x, 'camera.y': y, 'camera.z': z, 'camera.yaw': yaw, 'camera.pitch': pitch,
            'sun.elevation': 58, 'sun.azimuth': 242}


ROUTES = {
    'player.yard': ('water', 'rain=trade', yard),
    'player.ford': ('water', 'walk=river', ford),
    'player.break': ('water', 'walk=reef', breaker),
    'player.door': ('lighting', 'gi=screen&transmission=on', door),
    'player.store': ('lighting', 'journey=store&gi=screen&transmission=on&reflections=screen&bloom=on', store),
    'player.cargo': ('lighting', 'journey=cargo&gi=screen', cargo),
    'player.herd': ('clearing', 'herd=1&skinning=auto',
                    lambda t: {'clearing.shot': 1, 'clearing.sample': 10 if t >= 10 else -1}),
    'player.trail': ('clearing', 'skinning=auto', lambda t: {'clearing.shot': 19}),
    'player.pool': ('clearing', 'skinning=auto', lambda t: {'clearing.shot': 20}),
    # The world endpoint drives the same walk in live play and fixed captures.
    'player.bank': ('water', 'rain=slanted-shelter', lambda _: {}),
}


def replay(job):
    """A sparse, auditable control track. Keep tick zero held until the assets draw."""
    example, query, controls = ROUTES[job.passage]
    if example == 'water':
        query += '&quality=' + job.quality
    previous = {}
    edits = []
    for frame in range(job.seconds * job.fps + 1):
        inputs = {k: round(v, 6) if isinstance(v, float) else v for k, v in controls(frame/job.fps).items()}
        edits.append({k: v for k, v in inputs.items() if previous.get(k) != v})
        previous = inputs
    return dict(passage=job.passage, game=GAMES[example], example=example, route='?' + query,
                extent=[2560, 1440] if job.full else [960, 540], step=60//job.fps, edits=edits)
