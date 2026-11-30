struct Field { displacement:vec4<f32>, slope:vec4<f32>, velocity:vec4<f32>, }
fn add_field(a:Field,b:Field,w:f32)->Field {return Field(a.displacement+w*b.displacement,a.slope+w*b.slope,a.velocity+w*b.velocity);}
