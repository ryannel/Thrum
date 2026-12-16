// Dierssen (2019), eq. 7 for rolling whitewater. Evaluate the fit at
// the same 650, 550 and 460 nm liquid absorption as jet_scatter. The
// thin film retains the visible spectral shape at a lower mean albedo.
// Both reflectances represent patches, not a single bubble's interface.
fn froth(fresh:f32)->vec3<f32> {
    let whitecap=vec3(0.354634,0.391808,0.388577);
    let aged=whitecap*(0.18/0.378340);
    return mix(aged,whitecap,clamp(fresh,0.,1.))/3.14159265;
}
