// Projected area of the visible slopes per unit patch. The Walter
// approximation to Smith's Beckmann shadowing term, evaluated directly
// as mu * (1 + Lambda) so it has a finite grazing limit.
fn projected_slopes(d:vec3<f32>, mu:f32, c:mat2x2<f32>) -> f32 {
    let width=sqrt(max(0.0,2.0*dot(d.xz,c*d.xz)));
    if mu >= 1.6*width {return mu;}
    let a=mu/max(1e-8,width);
    return mu+width*max(0.,1.0+a*(0.396*a-1.259))/(3.535+2.181*a);
}

// Use the fragment's full slope distribution for the direct beam,
// just as for the diffuse sky. Coordinates belong to the same patch
// that supplies its slopes, including below an overturning sheet.
fn solar_glitter(slope:vec2<f32>, moments:vec3<f32>,
        view_dir:vec3<f32>, light:vec3<f32>, radius:f32)->f32 {
    let eye=view_dir.y-dot(view_dir.xz,slope);
    let lit=light.y-dot(light.xz,slope);
    let sum=view_dir+light;
    if lit<=0.0 || eye<=0.0 || sum.y<=1e-4 {return 0.;}
    let s=-sum.xz/sum.y;
    let delta=s-slope;
    let variance=max(vec2(0.),moments.xz);
    let limit=sqrt(variance.x*variance.y);
    let b=clamp(moments.y,-limit,limit);
    let c=mat2x2(variance.x,b,b,variance.y);
    // Reflect when (V+L).xz + (V+L).y * slope vanishes. Project
    // the uniform disc about the patch mean, where the slopes live.
    // The direction toward the disc centre can require an arbitrarily
    // steep slope at grazing angles, well outside this distribution.
    let p=light.xz+light.y*slope;
    let scale=0.25*radius*radius/(sum.y*sum.y);
    let diag=variance+scale*max(vec2(0.),1.0+slope*slope-p*p);
    let cross_term=b+scale*(slope.x*slope.y-p.x*p.y);
    let det=max(1e-18,diag.x*diag.y-cross_term*cross_term);
    let residual=diag.yx*delta-cross_term*delta.yx;
    let q=dot(delta,residual);
    if q>32.0*det {return 0.;}
    let probability=exp(-0.5*max(q,0.)/det)*inverseSqrt(det)/(2.0*3.14159265);
    let area=projected_slopes(view_dir,eye,c);
    let visible=lit/projected_slopes(light,lit,c);
    let f=water_fresnel(0.5*length(sum));
    // The conditional mean of a facet given reflection through this
    // broadened disc is slope + C (C + Cdisc)^-1 (s - slope).
    let facet=slope+c*(residual/det);
    let conversion=1.0+dot(facet,facet);
    return 0.25*probability*conversion*conversion*f*visible/max(1e-6,area);
}
