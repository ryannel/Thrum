// Cumulative distributions of the maximum, median and minimum
// of three uniform samples, blended with quadratic Bernstein weights.
// A uniform rank returns p in expectation. Every rank keeps the
// centre and the boundary of the moist parcel fixed.
fn wet_profile(p:f32,rank:f32)->f32{
    let t=2.0*rank-1.0;
    let shift=1.5*t+0.25*(3.0*t*t-1.0)*(1.0-2.0*p);
    return p+p*(1.0-p)*shift;
}
