// Entrained air in the first few metres below the free surface.
// One stock unit is the 0.12 m column used by shore births. A dilute
// population of radius r presents 3/(4r) times its volume to a ray.
// Discount forward scattering by the mean cosine of an air sphere.
// A 2.5 mm representative bubble rises through one e-fold in 2.4 s.
const AIR_COLUMN = 0.12;
const AIR_RADIUS = 0.00125;
const AIR_RISE = sqrt(9.81*AIR_RADIUS + 0.0000728/AIR_RADIUS);
const AIR_SCALE = 2.4 * AIR_RISE;
// Mean scattering cosine from area quadrature over a sphere with
// Snell refraction, Fresnel reflection and repeated internal paths.
// fresnel_tests integrates those paths independently in f64.
const AIR_TRANSPORT = 1.0 - 0.689038;
const AIR_OPACITY = AIR_TRANSPORT * AIR_COLUMN * 0.75 / AIR_RADIUS;

// Two downward and upward diffuse streams under a collimated beam.
// The first interaction reverses a fraction b of the transport flux.
// Subsequent scattering approaches the diffusion limit. The hemisphere
// fraction and the transport coefficient use the same spherical rays.
fn bubble_return(tau: f32) -> f32 {
    const b = 0.0232494 / AIR_TRANSPORT;
    let first = 1. - exp(-tau);
    let multiple = max(0., tau - first);
    return (b * first + 0.75 * multiple) / (1. + 0.75 * tau);
}

// Vertical attenuation in the high-scattering limit. Integrating
// sqrt(3 a b') with b' falling exponentially gives the scale 2H.
// The sky's downwelling coefficient stands in for diffuse absorption.
fn cloud_light(depth:f32, column:f32, d:vec3<f32>)->vec3<f32>{
    let a=2.0*AIR_SCALE;
    let transport=AIR_OPACITY*column/AIR_SCALE;
    let extra=sqrt(3.*d*transport)*a*(1.-exp(-depth/a));
    return exp(-(d*depth+extra));
}

fn bubble_transport(depth:f32, column:f32)->f32{
    // At most the whole path can be occupied by air. Retain the
    // dilute transport coefficient as an approximation in dense foam.
    return AIR_OPACITY*min(1./AIR_COLUMN,column*exp(-depth/AIR_SCALE)/AIR_SCALE);
}
