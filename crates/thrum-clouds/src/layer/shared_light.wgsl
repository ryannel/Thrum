// One light for the clouds that are drawn and for what they light (`Shade::with_shared_light`).
// The trace draws a sample with the same function that the sky overlay integrates, so a card
// under a deck gets the light of the deck above it.

// The share of a clear day's light that the ground gets under this sky. The sky chart's lower half
// is ground in clear daylight, so what looks down through it, or is lit by it, takes this share.
// The first picture of a sky has no reading yet and takes the weather's own estimate.
fn cloud_ground_share() -> f32 {
    if !SHARED_LIGHT { return 1.0; }
    let clear = environment_light.sky_diffuse[3].w;
    if environment_light.sky_diffuse[2].w == 0.0 || clear <= 1e-8 { return cloud.look.z; }
    let direct = dot(environment_directional.irradiance.rgb, REC709)
        * max(environment_directional.direction_to_light.y, 0.0);
    let diffuse = dot(environment_light.horizontal_irradiance.rgb, REC709);
    return clamp((diffuse + direct * (1.0 - environment_light.sky_diffuse[4].w)) / clear, 0.0, 1.0);
}

// What is under the horizon behind everything a march finds: its own light, with the share of the sky
// chart's in the fourth lane, and how far a view with this slope is into it and out of the haze that
// lies on the horizon. Land takes its share of the daylight at once.
struct CloudBelow {
    light: vec4<f32>,
    share: f32,
}

// A scene in an open sky has no land under it. Under its horizon is the air above it, clouds and all,
// and further down the air that hangs under the clouds: the chart's own where they are few, and under
// banks and decks the grey of the light that comes through. A floor of cloud has land's daylight.
fn cloud_below(ray: vec3<f32>) -> CloudBelow {
    let up = ray.y;
    if up >= 0.0 { return CloudBelow(vec4(0.0, 0.0, 0.0, 1.0), 0.0); }
    let land = vec4(0.0, 0.0, 0.0, cloud_ground_share());
    if !cloud_sky_is_open() {
        // From high up the last of the land lies behind haze, which has the light of this sky. Only a
        // closed deck darkens the haze as well.
        let away = max(atmosphere.camera_altitude.y, 0.0) / -up;
        let closed = select(0.0, smoothstep(0.8, 1.0, environment_light.sky_diffuse[4].w),
            SHARED_LIGHT && environment_light.sky_diffuse[2].w != 0.0);
        return CloudBelow(land, max(closed, exp(-away / 30000.0)));
    }
    if any(atmosphere.ground.rgb != vec3(0.0)) { return CloudBelow(land, smoothstep(0.0, FLOOR_HAZE, -up)); }
    var closed = 0.0;
    if environment_light.sky_diffuse[2].w != 0.0 {
        closed = smoothstep(0.2, 0.6, environment_light.sky_diffuse[4].w);
    }
    // The reading is of the last picture. Its share of the light it was read in holds when the Sun has
    // jumped since, and its light does not.
    let was = environment_light.sky_diffuse[3].w;
    let now = 2.0 * PI * dot(cloud_ambient[0].rgb, REC709)
        + dot(environment_directional.irradiance.rgb, REC709) * max(environment_directional.direction_to_light.y, 0.0);
    let changed = select(1.0, now / was, was > 1e-8);
    let grey = UNDER_DECK * changed * environment_light.horizontal_irradiance.rgb * mix(1.0, 0.8, smoothstep(0.0, 0.7, -up))
        * cloud_air_under_tower(atmosphere.camera_altitude.xyz + ray * HORIZON_AIR);
    return CloudBelow(vec4(grey * closed, 1.0 - closed), smoothstep(0.0, OPEN_HAZE, -up));
}
const REC709: vec3<f32> = vec3(0.2126, 0.7152, 0.0722);
const FLOOR_HAZE: f32 = 0.09;
const OPEN_HAZE: f32 = 0.2;
// How far off the air is that hides a horizon, in metres.
const HORIZON_AIR: f32 = 20000.0;
// What the air under a closed deck shows of the light that the deck lets through.
const UNDER_DECK: f32 = 0.54 / PI;

fn cloud_sky_is_open() -> bool {
    return SHARED_LIGHT && atmosphere.ground.w < 0.0;
}

fn cloud_below_seen(below: CloudBelow) -> vec4<f32> {
    return mix(vec4(0.0, 0.0, 0.0, 1.0), below.light, below.share);
}

// The share of its light that a thunderhead leaves the deck where this ray meets it. The view and the
// light on the ground both take it, so the ground is as dark as the deck above it. A thunderhead's
// shade is far wider than the way that a ray goes into a deck, so one share does for all of it.
var<private> cloud_deck_left: f32 = 1.0;

// That share at a place in x and z.
fn cloud_under_tower(at: vec2<f32>) -> f32 {
    let away = at - cloud.tower.xy;
    return 1.0 / (1.0 + cloud.tower.z / (1.0 + dot(away, away) * cloud.tower.w));
}

// How much brighter than the air at the eye the air on the way to a point is, where a thunderhead
// darkens the one more than the other. The light under a deck is only known where the eye is.
fn cloud_air_under_tower(world: vec3<f32>) -> f32 {
    if cloud.tower.z == 0.0 { return 1.0; }
    let eye = atmosphere.camera_altitude.xz;
    let way = world.xz - eye;
    let along = cloud_under_tower(eye + way / 6.0) + cloud_under_tower(eye + way * 0.5) + cloud_under_tower(eye + way * (5.0 / 6.0));
    return along / (3.0 * cloud_under_tower(eye));
}

// The depths above and below a point of a deck that a view from outside it has come this far into.
// The column's own depths leave out the billows cut from it, which a view passes through before it
// meets the deck, so those count for little: enough that what hangs lower is a little darker.
fn cloud_deck_depths(column: vec2<f32>, up: f32, transmission: f32) -> vec2<f32> {
    let total = column.x + column.y;
    let passed = -log(max(transmission, 1e-4)) * abs(up);
    let below = clamp((cloud.heights.x + 200.0 - atmosphere.camera_altitude.y) / 200.0, 0.0, 1.0);
    let above = clamp((atmosphere.camera_altitude.y + 200.0 - cloud.heights.y) / 200.0, 0.0, 1.0);
    let base = mix(column.y, min(column.y, passed + 0.4 * column.y), below);
    let top = mix(column.x, min(column.x, passed + 0.4 * column.x), above);
    return select(vec2(top, total - top), vec2(total - base, base), up > 0.0);
}

// Light in a deck that a view with this upward slope finds at a point with these depths above and
// below it: diffusion between two open faces (Eddington), with nothing lost on the way. The sources
// are the Sun on the top, the sky above and the ground below. What leaves the base is brightest
// overhead, 2.5 times what leaves toward the horizon, and as much light reaches the ground as
// crosses the deck.
fn cloud_deck_source(solar: vec3<f32>, phases: vec3<f32>, depths: vec2<f32>, ground: f32, up: f32) -> vec3<f32> {
    // Scattering turns light round by this much of its depth.
    let turned = (1.0 - cloud.erosion.z) * depths;
    let span = turned.x + turned.y + 4.0 / 3.0;
    // A cloud still has the Sun for a degree after the land has lost it, and `solar` fades with it.
    let mu = max(atmosphere.sun_lux.y, 0.01);
    var sun = 0.0;
    if any(solar > vec3(0.0)) {
        let k = 0.75 * mu / PI;
        let through = exp(-(turned.x + turned.y) / mu);
        let here = exp(-turned.x / mu);
        let slope = k * (mu + 2.0 / 3.0 - (mu - 2.0 / 3.0) * through) / span;
        let mean = k * (mu + 2.0 / 3.0) - slope * (turned.x + 2.0 / 3.0) - k * mu * here;
        sun = max(mean + up * (slope - k * here), 0.0);
        // Sunlight that was never turned round. Seen from below it glows about the disc through
        // thin deck, and all over the deck once it has been scattered often.
        sun += (1.0 - here) * k * here * (2.0 / 3.0 + up) * smoothstep(-0.1, 0.1, up)
            + cloud_solar_beam(phases, depths.x / mu, cloud.scattering.xyz);
    }
    // Each hemisphere's value is half its radiance. The land out to the horizon is not all of the
    // game's one colour.
    let land = mix(vec3(dot(cloud_ambient[1].rgb, REC709)), cloud_ambient[1].rgb, 0.4);
    let sky = 2.0 * cloud_ambient[0].rgb * max(turned.y + 2.0 / 3.0 + up, 0.0) / span;
    let below = 2.0 * ground * land * max(turned.x + 2.0 / 3.0 - up, 0.0) / span;
    // Water takes a little of the red out of light that is scattered often.
    let slate = exp(-(turned.x + turned.y) * vec3(0.009, 0.0033, 0.0));
    return (solar * sun + sky + below) * slate;
}

// A heap's light where nothing resolves its billows: the visible source with its local light at the
// mean, from the shared Sun path.
fn cloud_heap_source(point: vec3<f32>, world: vec3<f32>, solar: vec3<f32>, phases: vec3<f32>,
                     extinction: f32, ray: vec3<f32>, distance: f32) -> vec3<f32> {
    let path = mapping.path_border.xyz;
    let sun_depth = cloud_sun_depths(world, world.y).x;
    let lit = solar * cloud.look.x;
    let twilight = 1.0 - smoothstep(0.045, 0.22, atmosphere.sun_lux.y);
    let low = (1.0 - smoothstep(0.36, 0.62, atmosphere.sun_lux.y))
        * smoothstep(-0.11, -0.02, atmosphere.sun_lux.y);
    var horizon = vec4(0.0);
    if low > 0.0 {
        horizon = vec4(environment_sky_radiance(normalize(vec3(path.x, 0.06, path.z))), low);
    }
    return cloud_heap_light(point, CloudLowLight(0.0, vec3(0.0), 0.0), lit, phases, extinction, sun_depth,
        dot(ray, path), twilight, distance, horizon, vec4(0.0));
}

// How far this sky's cloud is a deck. The heaps of a sky that closes take the deck's light little by
// little, so that they go into it and do not stand before it as dark rags.
// A low Sun shines under a broken deck and in at its gaps, so its banks have a heap's light too.
fn cloud_deck_share(share: f32) -> f32 {
    if !SHARED_LIGHT { return share; }
    let deck = mix(share, 1.0, smoothstep(0.2, 0.8, cloud.physical.z));
    let low = 1.0 - smoothstep(0.05, 0.25, atmosphere.sun_lux.y);
    let gaps = 1.0 - smoothstep(0.88, 0.95, cloud.physical.z);
    return deck * (1.0 - 0.6 * low * gaps);
}

// A deck as it is drawn. Its thickness varies over the billows, a storm's the most, and thin parts
// let more light through. A bank in a broken deck is grey in the middle and bright at its rim.
fn cloud_drawn_deck(solar: vec3<f32>, phases: vec3<f32>, column: vec2<f32>, up: f32, transmission: f32) -> vec3<f32> {
    let total = column.x + column.y;
    let banks = 1.0 - smoothstep(0.85, 0.95, cloud.physical.z);
    let relief = max(mix(0.6, 0.95, smoothstep(4.0, 20.0, (1.0 - cloud.erosion.z) * total)), banks);
    let lobe = 0.44 * cloud_sample_billow.x + 0.38 * cloud_sample_billow.y + 0.18 * cloud_sample_billow.z;
    let rim = mix(1.0, clamp(total / 12.0, 0.2, 2.5), banks);
    let height = smoothstep(0.14, 0.86, lobe) - 0.5;
    let depths = cloud_deck_depths(column * rim * exp(-relief * height), up, transmission);
    // Under a high Sun a thin deck gives the same light at every thickness, and its folds still show.
    return cloud_deck_source(solar, phases, depths, cloud_ground, up) * ((1.0 + 0.3 * height) * cloud_deck_left);
}

// The air before a cloud. Under a closed deck it has no light of its own but the deck's and the
// ground's, about half of what the deck gives on the whole, and so the deck has no edge where the
// air hides it.
fn cloud_air(world: vec3<f32>, uv: vec2<f32>) -> EnvironmentAerial {
    if !SHARED_LIGHT || environment_light.sky_diffuse[2].w == 0.0 { return environment_aerial(world, uv); }
    let cover = environment_light.sky_diffuse[4].w;
    var air = environment_aerial_to_cloud(world, uv, cover);
    let under = UNDER_DECK * environment_light.horizontal_irradiance.rgb * (1.0 - air.transmission)
        * cloud_air_under_tower(world);
    air.scatter = mix(air.scatter, under, smoothstep(0.8, 1.0, cover));
    return air;
}

// Far off, one bank of a broken deck stands behind the gap in another. The coarse levels that a far
// view reads leave the gaps open, and a low Sun shows them as rows of bright dashes. This is what
// closes them: a bank with this share of the view at this distance, and none near by. When the Sun
// is gone the gaps are the brightest part of the sky, so they close nearer.
fn cloud_far_banks(camera: vec3<f32>, ray: vec3<f32>) -> vec2<f32> {
    if !SHARED_LIGHT || cloud.look.w == 0.0 || ray.y <= 0.0 || camera.y >= cloud.heights.x { return vec2(0.0); }
    let distance = (mix(cloud.heights.x, cloud.heights.y, 0.3) - camera.y) / ray.y;
    let reach = mix(0.5, 1.0, smoothstep(0.0, 0.17, atmosphere.sun_lux.y));
    return vec2(distance, 0.98 * cloud.look.w * smoothstep(10000.0 * reach, 26000.0 * reach, distance));
}

// The world of a march is flat, and a round one brings its deck down to the horizon. A view just
// above the horizon looks up enough to come through the deck before the march ends. In an open sky a
// view under the horizon looks where one at the horizon does, so that nothing marks the horizon.
fn cloud_march_ray(ray: vec3<f32>, camera: vec3<f32>) -> vec3<f32> {
    if !SHARED_LIGHT || camera.y >= cloud.heights.x { return ray; }
    let open = cloud_sky_is_open();
    if ray.y < -0.002 && !open { return ray; }
    let middle = 0.5 * (cloud.heights.x + cloud.heights.y) - camera.y;
    let lowest = middle / (0.7 * cloud.heights.w) * smoothstep(0.5, 1.0, cloud.physical.z);
    return vec3(ray.x, max(ray.y, select(lowest, max(lowest, 0.0001), open)), ray.z);
}

// The clear sky is drawn brighter than it is, and a cloud in it as much so for its own brightness.
// A sky that is all cloud is drawn as it is.
fn cloud_seen(part: CloudTransport) -> f32 {
    let removed = 1.0 - part.transmittance;
    if removed <= 0.0 || atmosphere.sun_lux.w <= 0.0 { return 1.0; }
    var cover = 0.0;
    if environment_light.sky_diffuse[2].w != 0.0 { cover = environment_light.sky_diffuse[4].w; }
    return mix(seen_brightness(atmosphere, part.scattering / (removed * atmosphere.sun_lux.w)), 1.0, cover);
}
