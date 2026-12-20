// Catalog for the Inputs declaration in effects.md.
pub mod effects {
    pub const NIGHT: ::thrum::ShaderAsset = ::thrum::ShaderAsset::new("effects/night");
    pub mod night {
        pub const HURT: ::thrum::ShaderInput<f32> =
            ::thrum::__derive::shader_input("effects/night", "hurt");
        pub const DUSK: ::thrum::ShaderInput<[f32; 3]> =
            ::thrum::__derive::shader_input("effects/night", "dusk");
    }
}
