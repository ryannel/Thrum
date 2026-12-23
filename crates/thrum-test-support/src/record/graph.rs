use super::difference;
use std::{fmt::Write as _, path::Path};
use thrum_render::{
    graph::{CompiledGraph, ResourceDescriptor, ResourceScope, TextureKind},
    registry_audit::{ResourceUse, resource_uses},
};

/// The compiled graphs of several variants of a scene, as text.
///
/// The first variant is written whole: its passes in the order they run, and under each pass the resources first
/// used there. Every other variant is written as its difference from the first, so a pass that every variant
/// shares is one line of the record, and the record says what each option adds.
#[derive(Default)]
pub struct GraphRecord {
    first: Option<(String, String)>,
    text: String,
}

impl GraphRecord {
    /// Add the variant `label`. `notes` holds lines of the test's own about it, such as its resident storage.
    pub fn add(&mut self, label: &str, graph: &CompiledGraph, notes: &str) {
        let body = describe(graph, notes);
        let Some((first, base)) = &self.first else {
            self.text = format!("== {label}\n{body}");
            self.first = Some((label.to_owned(), body));
            return;
        };
        let changed = difference(base, &body);
        self.text.push('\n');
        if changed.is_empty() {
            self.text.push_str(&format!("== {label}: as {first}\n"));
            return;
        }
        self.text
            .push_str(&format!("== {label}: as {first}, but\n"));
        for line in changed {
            self.text.push_str(&line);
            self.text.push('\n');
        }
    }

    /// Hold these graphs to the record at `path`; see [`super::check`].
    ///
    /// # Panics
    /// Fails if the record differs.
    #[track_caller]
    pub fn check(&self, path: impl AsRef<Path>) {
        super::check(path, &self.text);
    }
}

/// One graph's passes and resources, a line each, with `notes` before them.
///
/// # Panics
/// Panics if a lifetime names a pass or resource the graph does not hold.
pub fn describe(graph: &CompiledGraph, notes: &str) -> String {
    let names: Vec<&str> = graph.pass_names().collect();
    let mut text = format!(
        "passes declared {}, {} transient slots\n",
        ranges(&graph.pass_order),
        graph.transient_slots
    );
    for note in notes.lines() {
        writeln!(text, "{note}").expect("write to a string");
    }
    let uses: Vec<ResourceUse<'_>> = resource_uses(graph).collect();
    for (pass, name) in names.iter().enumerate() {
        writeln!(text, "{name}").expect("write to a string");
        for used in uses.iter().filter(|used| used.lifetime.first == pass) {
            let last = match used.lifetime.last {
                last if last == pass => "here only".to_owned(),
                last => format!("to {}", names[last]),
            };
            writeln!(text, "  {}, {last}", resource(used)).expect("write to a string");
        }
    }
    text
}

fn resource(used: &ResourceUse<'_>) -> String {
    let mut text = match used.descriptor {
        ResourceDescriptor::AccelerationStructure => "acceleration structure".to_owned(),
        ResourceDescriptor::Buffer { bytes, .. } => format!("buffer {bytes} bytes"),
        ResourceDescriptor::Texture {
            dimension,
            width,
            height,
            layers,
            mips,
            samples,
            format,
            ..
        } => {
            let shape = match dimension {
                TextureKind::Cube => format!("cube {width}"),
                TextureKind::D3 { depth } => format!("volume {width}x{height}x{depth}"),
                TextureKind::D2 => format!("texture {width}x{height}"),
            };
            let counted = |count: u32, what: &str| match count {
                1 => String::new(),
                _ => format!(" {count} {what}"),
            };
            format!(
                "{shape}{}{}{} {format:?}",
                counted(*layers, "layers"),
                counted(*mips, "mips"),
                counted(*samples, "samples")
            )
        }
    };
    let (kept, initialized) = match used.scope {
        ResourceScope::Transient => ("transient", true),
        ResourceScope::Imported { initialized } => ("imported", initialized),
        ResourceScope::Persistent { initialized, .. } => ("persistent", initialized),
        ResourceScope::History { initialized, .. } => ("history", initialized),
    };
    write!(text, ", {kept}").expect("write to a string");
    if let Some(slot) = used.lifetime.transient_slot {
        write!(text, " slot {slot}").expect("write to a string");
    }
    if !initialized {
        text.push_str(" undefined on entry");
    }
    if let Some(storage) = used.storage {
        write!(text, " ({storage})").expect("write to a string");
    }
    text
}

/// Indices in the order given, with each run of consecutive ones as `first-last`.
fn ranges(indices: &[usize]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &index in indices {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == index => *last = index,
            _ => runs.push((index, index)),
        }
    }
    let texts: Vec<String> = runs
        .iter()
        .map(|(first, last)| match last - first {
            0 => first.to_string(),
            _ => format!("{first}-{last}"),
        })
        .collect();
    texts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::{GraphRecord, ranges};
    use std::collections::BTreeSet;
    use thrum_render::{
        graph::{
            Access, AccessKind, CompiledGraph, FrameGraph, Pass, PassScope, ResourceDescriptor,
            ResourceScope, TextureKind,
        },
        timing::TimingCategory,
    };

    fn graph(encode: bool) -> CompiledGraph {
        let mut graph = FrameGraph::default();
        let colour = graph
            .resource(
                ResourceDescriptor::Texture {
                    dimension: TextureKind::D2,
                    width: 16,
                    height: 12,
                    layers: 1,
                    mips: 1,
                    samples: 1,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                },
                ResourceScope::Transient,
            )
            .expect("a colour target");
        let view = graph
            .resource(
                ResourceDescriptor::Buffer {
                    bytes: 64,
                    usage: wgpu::BufferUsages::UNIFORM,
                },
                ResourceScope::Imported { initialized: true },
            )
            .expect("a view uniform");
        let mut pass = |name: &str, accesses| {
            graph.pass(Pass {
                name: name.into(),
                scope: PassScope::Shared,
                pipeline: None,
                accesses,
                external_side_effect: true,
                timing: TimingCategory::Effects,
            });
        };
        pass(
            "forward",
            vec![
                Access::new(colour.clone(), 0..1, AccessKind::AttachmentClear),
                Access::new(view, 0..64, AccessKind::UniformRead),
            ],
        );
        if encode {
            pass(
                "encode",
                vec![Access::new(colour, 0..1, AccessKind::SampledRead)],
            );
        }
        graph.compile(1, &BTreeSet::new()).expect("a valid graph")
    }

    #[test]
    fn a_record_holds_one_graph_whole_and_the_rest_as_differences() {
        let mut record = GraphRecord::default();
        record.add("plain", &graph(false), "buffers 1\n");
        record.add("again", &graph(false), "buffers 1\n");
        record.add("encoded", &graph(true), "buffers 1\n");
        assert_eq!(
            record.text,
            "\
== plain
passes declared 0, 1 transient slots
buffers 1
forward
  texture 16x12 Rgba16Float, transient slot 0 (explicit store), here only
  buffer 64 bytes, imported, here only

== again: as plain

== encoded: as plain, but
- passes declared 0, 1 transient slots
+ passes declared 0-1, 1 transient slots
@ forward
-   texture 16x12 Rgba16Float, transient slot 0 (explicit store), here only
+   texture 16x12 Rgba16Float, transient slot 0 (sampled/copied/native/storage input), to encode
@ forward
+ encode
"
        );
        assert_eq!(ranges(&[0, 1, 2, 5, 4, 7, 8]), "0-2 5 4 7-8");
    }
}
