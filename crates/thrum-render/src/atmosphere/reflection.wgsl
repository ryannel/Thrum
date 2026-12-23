@group(0) @binding(1) var reflection_sky: texture_2d<f32>;
@group(0) @binding(2) var reflection_sampler: sampler;
@group(0) @binding(3) var reflection_output: texture_storage_2d_array<rgba16float,write>;
@group(0) @binding(4) var<storage,read> prefilter_samples: array<vec4<f32>>;
