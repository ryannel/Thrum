//! Shared showcase ambient occlusion request and resolved selection report.

// All showcase entry points use this request before preparing a scene.
pub(crate) fn showcase_occlusion(
    content: crate::GameContent,
    cooked_valley: bool,
    proving_value: Option<&str>,
) -> Result<thrum_render::capabilities::AmbientOcclusionRequest, String> {
    use thrum_render::capabilities::{AmbientOcclusionMethod, AmbientOcclusionRequest};
    let Some(value) = proving_value else {
        return Ok(if cooked_valley || content == crate::GameContent::Exit {
            AmbientOcclusionRequest::Radius {
                metres: 1.0,
                preferred: AmbientOcclusionMethod::ScreenSpace,
            }
        } else {
            AmbientOcclusionRequest::Off
        });
    };
    if !cfg!(feature = "proving") {
        return Err("an ambient occlusion override requires the proving build".to_owned());
    }
    if value == "off" {
        return Ok(AmbientOcclusionRequest::Off);
    }
    let (preferred, radius) = value
        .strip_prefix("traced:")
        .map_or((AmbientOcclusionMethod::ScreenSpace, value), |radius| {
            (AmbientOcclusionMethod::Traced, radius)
        });
    let metres = radius
        .parse::<f32>()
        .ok()
        .filter(|radius| radius.is_finite() && *radius > 0.0)
        .ok_or("ambient occlusion must be off, a positive radius in metres or traced:<radius>")?;
    Ok(AmbientOcclusionRequest::Radius { metres, preferred })
}

#[cfg(any(feature = "proving", target_arch = "wasm32"))]
pub(crate) fn ambient_selection(
    selection: thrum_render::capabilities::AmbientOcclusionSelection,
) -> serde_json::Value {
    serde_json::json!({
        "requested": format!("{:?}", selection.requested),
        "method": match selection.method {
            Some(thrum_render::capabilities::AmbientOcclusionMethod::ScreenSpace) => "screen-space",
            Some(thrum_render::capabilities::AmbientOcclusionMethod::Traced) => "traced",
            None => "off",
        },
        "radius": selection.radius,
        "settle_frames": (selection.method == Some(thrum_render::capabilities::AmbientOcclusionMethod::ScreenSpace))
            .then_some(thrum_render::synthetic::SCREEN_OCCLUSION_SETTLE_FRAMES),
        "fallback": selection.fallback.map(|reason| format!("{reason:?}")),
    })
}

/// LIGHTING: the proving ground's global illumination request. Off unless a proving launch
/// names `off`, `screen:<reach>` or `probes:<reach>` in metres.
pub(crate) fn showcase_global_illumination(
    proving_value: Option<&str>,
) -> Result<thrum_render::capabilities::GlobalIlluminationRequest, String> {
    use thrum_render::capabilities::GlobalIlluminationRequest;
    let Some(value) = proving_value else {
        return Ok(GlobalIlluminationRequest::Off);
    };
    if !cfg!(feature = "proving") {
        return Err("a global illumination request requires the proving build".to_owned());
    }
    if value == "off" {
        return Ok(GlobalIlluminationRequest::Off);
    }
    let refusal =
        || "global illumination must be off, screen:<reach> or probes:<reach> in metres".to_owned();
    let (method, reach) = value.split_once(':').ok_or_else(refusal)?;
    let reach = reach
        .parse::<f32>()
        .ok()
        .filter(|reach| reach.is_finite() && *reach > 0.0)
        .ok_or_else(refusal)?;
    match method {
        "screen" => Ok(GlobalIlluminationRequest::Screen { reach }),
        "probes" => Ok(GlobalIlluminationRequest::Probes { reach }),
        _ => Err(refusal()),
    }
}

#[cfg(any(feature = "proving", target_arch = "wasm32"))]
pub(crate) fn global_illumination_report(
    selection: thrum_render::capabilities::GlobalIlluminationSelection,
) -> serde_json::Value {
    serde_json::json!({
        "requested": format!("{:?}", selection.requested),
        "method": match selection.method {
            Some(thrum_render::capabilities::GlobalIlluminationMethod::Screen) => "screen",
            Some(thrum_render::capabilities::GlobalIlluminationMethod::Probes) => "probes",
            None => "off",
        },
        "reach": selection.reach,
        "fallback": selection.fallback.map(|reason| format!("{reason:?}")),
    })
}

/// LIGHTING: the proving ground's reflections request. Off unless a proving launch
/// names `off` or `screen`.
pub(crate) fn showcase_reflections(
    proving_value: Option<&str>,
) -> Result<thrum_render::capabilities::ReflectionsRequest, String> {
    use thrum_render::capabilities::ReflectionsRequest;
    let Some(value) = proving_value else {
        return Ok(ReflectionsRequest::Off);
    };
    if !cfg!(feature = "proving") {
        return Err("a reflections request requires the proving build".to_owned());
    }
    match value {
        "off" => Ok(ReflectionsRequest::Off),
        "screen" => Ok(ReflectionsRequest::Screen),
        _ => Err("reflections must be off or screen".to_owned()),
    }
}

#[cfg(any(feature = "proving", target_arch = "wasm32"))]
pub(crate) fn reflections_report(
    selection: thrum_render::capabilities::ReflectionsSelection,
) -> serde_json::Value {
    serde_json::json!({
        "requested": format!("{:?}", selection.requested),
        "method": match selection.method {
            Some(thrum_render::capabilities::ReflectionsMethod::Screen) => "screen",
            None => "off",
        },
    })
}

#[cfg(test)]
mod occlusion_launch {
    use super::showcase_occlusion;
    use crate::GameContent::{Exit, Grid};
    use thrum_render::capabilities::{AmbientOcclusionMethod, AmbientOcclusionRequest};

    #[test]
    fn showcase_uses_one_default_and_checks_proving_overrides() {
        let expected = AmbientOcclusionRequest::Radius {
            metres: 1.0,
            preferred: AmbientOcclusionMethod::ScreenSpace,
        };
        assert_eq!(showcase_occlusion(Grid, true, None).unwrap(), expected);
        assert_eq!(showcase_occlusion(Exit, false, None).unwrap(), expected);
        assert_eq!(
            showcase_occlusion(Grid, false, None).unwrap(),
            AmbientOcclusionRequest::Off
        );
        for input in ["0", "-1", "NaN", "inf", "traced:0", "traced:NaN", "unset"] {
            assert!(
                showcase_occlusion(Exit, false, Some(input)).is_err(),
                "{input}"
            );
        }
        for (value, request) in [
            ("off", AmbientOcclusionRequest::Off),
            (
                "2",
                AmbientOcclusionRequest::Radius {
                    metres: 2.0,
                    preferred: AmbientOcclusionMethod::ScreenSpace,
                },
            ),
            (
                "traced:3",
                AmbientOcclusionRequest::Radius {
                    metres: 3.0,
                    preferred: AmbientOcclusionMethod::Traced,
                },
            ),
        ] {
            let result = showcase_occlusion(Grid, true, Some(value));
            if cfg!(feature = "proving") {
                assert_eq!(result.unwrap(), request);
            } else {
                assert!(result.is_err());
            }
        }
    }

    #[test]
    fn global_illumination_defaults_off_and_checks_proving_requests() {
        use super::showcase_global_illumination;
        use thrum_render::capabilities::GlobalIlluminationRequest;
        assert_eq!(
            showcase_global_illumination(None).unwrap(),
            GlobalIlluminationRequest::Off
        );
        assert_eq!(
            showcase_global_illumination(Some("screen:2")).unwrap(),
            GlobalIlluminationRequest::Screen { reach: 2.0 }
        );
        assert_eq!(
            showcase_global_illumination(Some("probes:8")).unwrap(),
            GlobalIlluminationRequest::Probes { reach: 8.0 }
        );
        for input in [
            "screen",
            "screen:0",
            "screen:-1",
            "screen:NaN",
            "screen:inf",
            "rays:1",
            "on",
        ] {
            assert!(
                showcase_global_illumination(Some(input)).is_err(),
                "{input}"
            );
        }
    }
}
