use super::{Screen, TestGame, Value, json};
use std::collections::BTreeSet;

pub(in crate::game::recording) fn changes(before: &Value, after: &Value) -> Vec<Value> {
    let keys = |v: &Value| {
        v.as_object()
            .into_iter()
            .flat_map(|m| m.keys().cloned())
            .collect::<BTreeSet<_>>()
    };
    keys(before)
        .union(&keys(after))
        .filter(|&key| before[key] != after[key])
        .map(|key| json!({"path":key,"before":before[key],"after":after[key]}))
        .collect()
}

use crate::{Data, Pose2d, Shape2d, Sprite, Transform2d, data::Stored};

struct Projection {
    centre: [f32; 2],
    extent: [f32; 2],
    density: f32,
}

impl Projection {
    fn bounds(&self, pose: Pose2d, size: [f32; 2], pivot: [f32; 2]) -> ([f32; 4], [f32; 4]) {
        let (sin, cos) = pose.turn.sin_cos();
        let [x, y] = pose.position;
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for u in [-pivot[0], size[0] - pivot[0]] {
            for v in [pivot[1], pivot[1] - size[1]] {
                let corner = [
                    x + pose.scale * (u * cos - v * sin),
                    y + pose.scale * (u * sin + v * cos),
                ];
                for i in 0..2 {
                    min[i] = min[i].min(corner[i]);
                    max[i] = max[i].max(corner[i]);
                }
            }
        }
        let world = [min[0], min[1], max[0] - min[0], max[1] - min[1]];
        // Both boxes describe the extracted quad. World y points up, pixels down.
        let screen = [
            self.extent[0] * 0.5 + (min[0] - self.centre[0]) * self.density,
            self.extent[1] * 0.5 - (max[1] - self.centre[1]) * self.density,
            world[2] * self.density,
            world[3] * self.density,
        ];
        (world, screen)
    }
}

impl Screen {
    pub(super) fn snapshot(&self, game: &mut TestGame) -> Value {
        let camera = game.screen().camera2d();
        let extent = self.extent.map(|v| v as f32);
        let (density, exact) = camera.bounds(extent);
        let projection = Projection {
            centre: camera.centre,
            extent,
            density,
        };
        let state = &game.authority.state;
        let mut items = json!({"camera":{"centre":camera.centre,"pixels_per_unit":density,"exact":exact},
            "scene":state.scene,"phase":state.phase,"focus":self.display.focus_node(),"context":game.screen.input.context.0});
        let interface = game.screen.interface.borrow();
        let mut layout = self.display.trace_witness();
        // Internal action IDs include Rust's host-sized hashing. Identify
        // controls in a report by their submitted router nodes on both targets.
        let mut nodes = std::collections::BTreeMap::new();
        if let Some(rows) = layout["layout"].as_array_mut() {
            for row in rows {
                if let Some(key) = row
                    .as_object_mut()
                    .and_then(|row| row.remove("key"))
                    .and_then(|v| v.as_str()?.parse::<u64>().ok())
                {
                    nodes.insert(key, row["node"].clone());
                }
            }
        }
        if let Some(node) = self.submitted.as_ref().and_then(|frame| frame.highlight)
            && let Some(control) = layout["layout"]
                .as_array()
                .and_then(|rows| rows.iter().find(|row| row["node"] == node))
        {
            items["focus_highlight"] = control.clone();
        }
        items["layout"] = layout["layout"].take();
        items["touch"] = layout["touch"].take();
        items["modal"] = json!(interface.modal());
        items["controls"] = json!(
            interface
                .controls()
                .map(|c| json!({"node":nodes.get(&c.id),"choice_key":crate::game::play::hosted::interface::trace::choice_key(c),"label":c.label,"detail":c.detail,"enabled":c.enabled}))
                .collect::<Vec<_>>()
        );
        items["text"] = json!(
            interface
                .submitted
                .iter()
                .flat_map(|g| &g.elements)
                .filter_map(|e| match e {
                    crate::frame::ui::Element::Text(text, ..) => Some(text),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
        if let Some(view) = game.screen.view3d {
            items["camera"] = super::solids::camera(view);
            self.drawn_models(game, view, &mut items);
        } else {
            self.drawn_world(game, &projection, &mut items);
        }
        for voice in game.screen.speaker.borrow().sounding() {
            let mut item = json!({"sound":format!("{:?}",voice.sound),"volume":voice.volume,
                "pitch":voice.pitch,"held":voice.held,"at":voice.at.dev_read()});
            sounds_in_depth(&mut item, voice.at3d, voice.muffle);
            items[format!("sound/{:032x}", voice.entity.0)] = item;
        }
        let speaker = game.screen.speaker.borrow();
        let played = speaker.played().map(|s| {
            let mut item = json!({"sound":format!("{:?}",s.sound),"volume":s.volume,"pitch":s.pitch,
                "radius":s.radius,"limit":s.limit,"at":s.at.dev_read()});
            sounds_in_depth(&mut item, s.at3d, s.muffle);
            item
        });
        items["sounds"] = played.collect();
        drop(speaker);
        items["rumble"] = json!(
            crate::frame::pad::take_rumble(&game.screen.input.remap)
                .iter()
                .map(|p| json!({"strength":p.strength,"seconds":p.seconds}))
                .collect::<Vec<_>>()
        );
        items
    }

    fn drawn_world(&self, game: &TestGame, projection: &Projection, items: &mut Value) {
        let state = &game.authority.state;
        let world = game.runtime.read();
        let mut entities = Vec::new();
        crate::runtime::collect_entities(&world, &mut entities);
        let looks = game.screen.looks.borrow();
        let Some(page) = game.runtime.latest() else {
            return;
        };
        let stage = game.stage(&page, 1.0);
        let elapsed = crate::Seconds::from_ticks(
            state.tick_number(game.committed_tick()),
            game.authority.program.rate(),
        )
        .num()
        .float();
        for (entity, handle) in entities {
            if state.tree.is_disabled(entity) {
                continue;
            }
            let place = |entity| game.get::<Transform2d>(entity).ok();
            if place(entity).is_none() {
                continue;
            }
            let (pose, hidden) = if page.component::<Stored<Transform2d>>(handle).is_some() {
                stage.undressed2d(entity, Some(&looks.dressing))
            } else {
                // A game with no camera and no frame function publishes nothing to draw from.
                let at = state.tree.world(entity, place);
                (Pose2d::sample(at, None, 1.0, false, false), false)
            };
            if hidden {
                continue;
            }
            let prefab = super::solids::prefab(game, &world, handle);
            let id = format!("{:032x}", entity.0);
            if let Ok(shape) = game.get::<Shape2d>(entity) {
                let size = [shape.size.x.float(), shape.size.y.float()];
                let (world, screen) = projection.bounds(pose, size, size.map(|v| v * 0.5));
                items[format!("shape/{id}")] = json!({"entity":id,"prefab":prefab,"position":pose.position,"turn":pose.turn,"shape":shape.dev_read(),"bounds":screen,"world_bounds":world});
            }
            if let Ok(sprite) = game.get::<Sprite>(entity) {
                let dressing = looks.dressing.get(&entity);
                if dressing.is_some_and(|d| d.hidden) {
                    continue;
                }
                let mut pose = pose;
                // The trace's pose has one scale: give it the width's.
                pose.scale *= dressing.and_then(|d| d.scale).map_or(1.0, |[x, _]| x);
                pose.turn += dressing.and_then(|d| d.turn).unwrap_or(0.0);
                if let Some([dx, dy]) = dressing.and_then(|d| d.offset) {
                    pose.position[0] += dx;
                    pose.position[1] += dy;
                }
                let playing = dressing
                    .and_then(|d| d.playing)
                    .map(|p| (p.clip, (game.screen.seconds - p.since).max(0.0)))
                    .or_else(|| sprite.clip.map(|clip| (clip, elapsed)));
                let frame = playing
                    .and_then(|(clip, t)| self.assets.clips.get(&clip.id)?.frame(t))
                    .or_else(|| self.assets.frames.get(&sprite.asset.id));
                let flip = dressing.is_some_and(|d| d.flip);
                let metrics =
                    frame.and_then(|f| self.assets.metrics.get(f.metrics_sheet).copied().flatten());
                let bounds = metrics.map(|(size, mut pivot, unit)| {
                    if flip {
                        pivot[0] = size[0] - pivot[0];
                    }
                    projection.bounds(pose, size.map(|v| v / unit), pivot.map(|v| v / unit))
                });
                items[format!("sprite/{id}")] = json!({"entity":id,"prefab":prefab,"position":pose.position,"turn":pose.turn,"scale":pose.scale,
                    "asset":format!("{:?}",sprite.asset),"frame":frame.map(|f|&f.name),"bounds":bounds.map(|b|b.1),"world_bounds":bounds.map(|b|b.0), "flip":flip,
                    "flash":dressing.and_then(|d| d.flash_until).is_some_and(|end|end>game.screen.seconds), "layer":sprite.layer,
                    "tint":dressing.and_then(|d|d.tint).unwrap_or(sprite.tint).dev_read()});
            }
        }
        items["effects"]=json!(looks.bursts.iter().map(|burst| {
            let (position,size)=burst.quad();
            let pose=Pose2d{position,scale:1.0,..Pose2d::default()};
            let (world, screen)=projection.bounds(pose,size,size.map(|v|v*0.5));
            json!({"effect":format!("{:?}",burst.effect),"position":position,"color":burst.color.dev_read(),"world_bounds":world,"bounds":screen})
        }).collect::<Vec<_>>());
        let program = &game.authority.program;
        let (tiles, _) = program.level(state.scene);
        for (piece, layer) in state.level.drawn_layers(tiles) {
            layer.visit(tiles,&program.content,|sheet,tile,at,size,top|{
                let pose=Pose2d{position:[at.x.float(),at.y.float()],scale:1.0,..Pose2d::default()};
                let size=size.float();
                let (world, screen) = projection.bounds(pose, [size; 2], [size * 0.5; 2]);
                items[format!("tile/{piece:?}/{:?}",pose.position)]=json!({"asset":sheet,"frame":tile,"top":top,"position":pose.position,"bounds":screen,"world_bounds":world});
            });
        }
    }
}

/// A sound's place in a 3D scene and what a wall takes of it, for the sounds that have either.
fn sounds_in_depth(item: &mut Value, at: Option<crate::Vec3>, muffle: f32) {
    if at.is_some() {
        item["at3d"] = at.dev_read();
    }
    if muffle > 0.0 {
        item["muffle"] = json!(muffle);
    }
}
