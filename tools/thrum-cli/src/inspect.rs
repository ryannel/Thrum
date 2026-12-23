//! Local cooker capability reporting and content inspection for `thrum inspect` and `thrum mcp`.

use std::{
    io::Write,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};
use thrum_cook::inspect::{
    ContentCapabilities, InspectDetails, InspectError, InspectReport, capabilities, inspect_path,
};

use crate::{Result, refusal::Refusal};

/// Run `thrum inspect` from the CLI.
pub(crate) fn run_cli(
    directory: &Path,
    path: Option<&Path>,
    json: bool,
    out: &mut dyn Write,
) -> Result<()> {
    if json {
        let report = match path {
            None => serde_json::to_string(&capabilities())?,
            Some(path) => {
                let report = inspect_path(&resolve(directory, path))
                    .map_err(|error| Refusal::told(error_json(&error)))?;
                serde_json::to_string(&report)?
            }
        };
        // Read back from text, so that a short float stays as short as the cooker wrote it.
        let mut report: Value = serde_json::from_str(&report)?;
        report["success"] = true.into();
        writeln!(out, "{}", serde_json::to_string_pretty(&report)?)?;
    } else if let Some(path) = path {
        write_report_text(&inspect_path(&resolve(directory, path))?, out)?;
    } else {
        write_capabilities_text(&capabilities(), out)?;
    }
    Ok(())
}

/// Run the `inspect` MCP tool.
pub(crate) fn run_mcp(directory: &Path, input: &Value) -> Value {
    match input.get("path") {
        None | Some(Value::Null) => {
            let caps = capabilities();
            serde_json::to_value(&caps).unwrap_or_else(|error| {
                json!({
                    "error": format!("failed to serialize capabilities: {error}"),
                    "error_code": "internal-error",
                })
            })
        }
        Some(Value::String(raw)) => {
            let target = resolve(directory, Path::new(raw));
            match inspect_path(&target) {
                Ok(report) => serde_json::to_string(&report)
                    .and_then(|text| serde_json::from_str(&text))
                    .unwrap_or_else(|error| {
                        json!({
                            "error": format!("failed to serialize inspection report: {error}"),
                            "error_code": "internal-error",
                        })
                    }),
                Err(error) => error_json(&error),
            }
        }
        Some(_) => json!({
            "error": "path must be a string",
            "error_code": "invalid-argument",
        }),
    }
}

fn resolve(directory: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        directory.join(path)
    }
}

fn error_json(error: &InspectError) -> Value {
    match error {
        InspectError::UnsupportedFormat {
            path,
            format,
            supported_cooker_formats,
            supported_inspect_formats,
        } => json!({
            "error": error.to_string(),
            "error_code": "unsupported-format",
            "path": path.display().to_string(),
            "format": format,
            "supported_cooker_formats": supported_cooker_formats,
            "supported_inspect_formats": supported_inspect_formats,
        }),
        InspectError::MissingInputs { path, missing } => json!({
            "error": error.to_string(),
            "error_code": "missing-inputs",
            "path": path.display().to_string(),
            "missing_inputs": missing,
        }),
        InspectError::InvalidSource { path, reason } => json!({
            "error": error.to_string(),
            "error_code": "invalid-source",
            "path": path.display().to_string(),
            "reason": reason,
        }),
        InspectError::Io { path, source } => json!({
            "error": error.to_string(),
            "error_code": "io-error",
            "path": path.display().to_string(),
            "reason": source.to_string(),
        }),
    }
}

fn write_capabilities_text(caps: &ContentCapabilities, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(
        out,
        "cooker {} (container format v{})",
        caps.cooker.cooker_version, caps.cooker.container_format
    )?;
    writeln!(out, "cookable sources:")?;
    for source in &caps.cooker.sources {
        let products: Vec<String> = source
            .produces
            .iter()
            .map(|p| format!("{} ({})", p.kind, p.version))
            .collect();
        writeln!(
            out,
            "  {} [{}] -> {}",
            source.kind,
            source.patterns.join(", "),
            products.join(", ")
        )?;
    }
    writeln!(out, "inspectable formats:")?;
    for item in &caps.inspectable {
        let mode = if item.cookable {
            "cookable"
        } else {
            "inspect-only"
        };
        writeln!(
            out,
            "  {} [{}] ({mode})",
            item.kind,
            item.patterns.join(", ")
        )?;
    }
    Ok(())
}

fn write_report_text(report: &InspectReport, out: &mut dyn Write) -> std::io::Result<()> {
    writeln!(out, "file: {}", report.path)?;
    writeln!(
        out,
        "kind: {} ({})",
        report.kind,
        if report.cookable {
            "cookable"
        } else {
            "inspect-only"
        }
    )?;
    if !report.produces.is_empty() {
        let products: Vec<String> = report
            .produces
            .iter()
            .map(|p| format!("{} ({})", p.kind, p.version))
            .collect();
        writeln!(out, "produces: {}", products.join(", "))?;
    }
    match &report.details {
        InspectDetails::Mesh(mesh) => {
            writeln!(
                out,
                "counts: {} nodes, {} meshes, {} primitives, {} vertices, {} triangles",
                mesh.node_count,
                mesh.mesh_count,
                mesh.primitive_count,
                mesh.vertex_count,
                mesh.triangle_count
            )?;
            writeln!(
                out,
                "bounds: min [{:.4}, {:.4}, {:.4}] max [{:.4}, {:.4}, {:.4}]",
                mesh.bounds.min[0],
                mesh.bounds.min[1],
                mesh.bounds.min[2],
                mesh.bounds.max[0],
                mesh.bounds.max[1],
                mesh.bounds.max[2]
            )?;
            writeln!(out, "materials: {}", mesh.material_count)?;
            for material in &mesh.materials {
                if material.textures.is_empty() {
                    writeln!(out, "  [{}] {}", material.index, material.name)?;
                } else {
                    writeln!(
                        out,
                        "  [{}] {} (textures: {})",
                        material.index,
                        material.name,
                        material.textures.join(", ")
                    )?;
                }
            }
        }
        InspectDetails::AnimationRig(rig) => {
            writeln!(out, "convention: {}", rig.convention)?;
            writeln!(
                out,
                "counts: {} joints, {} vertices, {} triangles, {} clips",
                rig.joint_count, rig.vertex_count, rig.triangle_count, rig.clip_count
            )?;
            writeln!(
                out,
                "bounds: min [{:.4}, {:.4}, {:.4}] max [{:.4}, {:.4}, {:.4}]",
                rig.bounds.min[0],
                rig.bounds.min[1],
                rig.bounds.min[2],
                rig.bounds.max[0],
                rig.bounds.max[1],
                rig.bounds.max[2]
            )?;
            writeln!(out, "joints: {}", rig.joints.join(", "))?;
            for clip in &rig.clips {
                writeln!(
                    out,
                    "clip: {} ({:.3}s, {} frames)",
                    clip.name, clip.duration_seconds, clip.frame_count
                )?;
            }
        }
        InspectDetails::InstanceList(list) => {
            writeln!(out, "version: {}", list.version)?;
            writeln!(out, "instances: {}", list.instance_count)?;
            if let Some(extent) = list.extent {
                writeln!(
                    out,
                    "extent: min [{:.4}, {:.4}, {:.4}] max [{:.4}, {:.4}, {:.4}] size [{:.4}, {:.4}, {:.4}]",
                    extent.min[0],
                    extent.min[1],
                    extent.min[2],
                    extent.max[0],
                    extent.max[1],
                    extent.max[2],
                    extent.size[0],
                    extent.size[1],
                    extent.size[2]
                )?;
            }
            if !list.assets.is_empty() {
                let assets: Vec<String> = list
                    .assets
                    .iter()
                    .map(|a| format!("{} x{}", a.asset, a.count))
                    .collect();
                writeln!(out, "assets: {}", assets.join(", "))?;
            }
        }
        InspectDetails::Source(source) => {
            writeln!(out, "bytes: {}", source.byte_len)?;
        }
    }
    Ok(())
}
