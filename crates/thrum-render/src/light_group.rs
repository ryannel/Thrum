//! Forward light group (group 1), shared by primary and secondary scenes.

macro_rules! bindings {
    ($($name:ident = $slot:literal, $owner:literal;)+) => {
        $(pub(crate) const $name: u32 = $slot;)+
        #[cfg(test)]
        pub(crate) mod tests {
            pub(crate) const CLAIMS: &[(&str, u32, &str)] =
                &[$((stringify!($name), super::$name, $owner)),+];
        }
    };
}

bindings! {
    LIGHT = 0, "ATMOSPHERE light";
    LOCAL_LIGHTS = 1, "ATMOSPHERE local lights";
    CLUSTER_HEADS = 2, "ATMOSPHERE cluster heads";
    CLUSTER_INDICES = 3, "ATMOSPHERE cluster indices";
    AERIAL_SCATTER = 4, "ATMOSPHERE aerial scatter";
    AERIAL_TRANSMITTANCE = 5, "ATMOSPHERE aerial transmittance";
    AERIAL_SAMPLER = 6, "ATMOSPHERE aerial sampler";
    AERIAL_FRAME = 7, "ATMOSPHERE aerial frame";
    SKY_REFLECTION = 8, "ATMOSPHERE sky reflection";
    SKY_DFG = 9, "ATMOSPHERE sky dfg";
    SKY_REFLECTION_SAMPLER = 10, "ATMOSPHERE sky reflection sampler";
    SURFACE_TRANSMITTANCE = 11, "ATMOSPHERE surface transmittance";
    SCENE_EXPOSURE = 12, "ATMOSPHERE scene exposure";
    CLOUD_OPTICAL_DEPTH = 13, "ATMOSPHERE cloud optical depth";
    CLOUD_FIELD = 14, "ATMOSPHERE cloud field";
    SCENE_STRUCTURE = 15, "RAY-TRACING scene structure";
    LAMP_MAPS = 16, "RAY-TRACING lamp maps";
    LAMP_MAP_DISTANCES = 17, "RAY-TRACING lamp map distances";
    ENVIRONMENT_LIGHT = 18, "ATMOSPHERE environment light";
    SOFT_FRAME = 19, "RAY-TRACING soft frame";
    SOFT_VALUES = 20, "RAY-TRACING soft values";
    SOFT_SAMPLES = 21, "RAY-TRACING soft samples";
    GROUND_BAND = 22, "ATMOSPHERE ground band";
    GROUND_BAND_MAPPING = 23, "ATMOSPHERE ground band mapping";
    AMBIENT_FRAME = 24, "RAY-TRACING ambient frame";
    AMBIENT_HISTORY = 25, "RAY-TRACING ambient history";
    WETNESS_FIELD = 26, "PUDDLES wetness field";
    SUN_PATH_FIELD = 27, "WATERS Sun-path field";
    SUN_PATH_COLUMNS = 28, "WATERS Sun-path columns";
    SUN_PATH_SAMPLER = 29, "WATERS Sun-path sampler";
    CHART_LIGHTING = 30, "ATMOSPHERE chart lighting";
    REFLECTION_TAGS = 31, "ATMOSPHERE reflection tags";
    SUN_PATH_MAPPING = 32, "WATERS Sun-path mapping";
    BOUNCE_FRAME = 33, "LIGHTING screen-space bounce frame";
    BOUNCE_HISTORY = 34, "LIGHTING screen-space bounce history";
    PROBE_CONFIG = 35, "LIGHTING probe volume config";
    PROBE_STATES = 36, "LIGHTING probe volume states";
    PROBE_IRRADIANCE_ATLAS = 37, "LIGHTING probe volume irradiance";
    PROBE_DISTANCE_ATLAS = 38, "LIGHTING probe volume distance";
    PROBE_SAMPLER = 39, "LIGHTING probe volume sampler";
    REFLECTION_FRAME = 40, "LIGHTING screen-space reflection frame";
    REFLECTION_IMAGE = 41, "LIGHTING screen-space reflection image";
    REFLECTION_EXPOSURE = 42, "LIGHTING screen-space reflection exposure";
    LAMP_MAP_SAMPLER = 43, "RAY-TRACING lamp map sampler";
}
