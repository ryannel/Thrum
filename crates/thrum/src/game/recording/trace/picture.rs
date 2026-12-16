use super::{Screen, TestGame, Value, json};
use std::collections::BTreeSet;

pub(super) fn changes(before: &Value, after: &Value) -> Vec<Value> {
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

use crate::{Data, Pose2d, Shape2d, Sprite, Transform2d, frame::camera::Target};

struct Projection {
    centre: [f32; 2],
    extent: [f32; 2],
    density: f32,
}

impl Projection {
    fn bounds(&self, pose: Pose2d, size: [f32; 2], pivot: [f32; 2]) -> [f32; 4] {
        let (sin, cos) = pose.turn.sin_cos();
        let [x, y] = pose.position;
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for u in [-pivot[0], size[0] - pivot[0]] {
            for v in [pivot[1], pivot[1] - size[1]] {
                let px = x - self.centre[0] + pose.scale * (u * cos - v * sin);
                let py = y - self.centre[1] + pose.scale * (u * sin + v * cos);
                let screen = [
                    self.extent[0] * 0.5 + px * self.density,
                    self.extent[1] * 0.5 - py * self.density,
                ];
                for i in 0..2 {
                    min[i] = min[i].min(screen[i]);
                    max[i] = max[i].max(screen[i]);
                }
            }
        }
        [min[0], min[1], max[0] - min[0], max[1] - min[1]]
    }
}

impl Screen {
    pub(super) fn follow(game: &mut TestGame, dt: f32, entering: bool) {
        let mut camera = game.screen().camera2d();
        let target = match camera.target {
            Target::Point => None,
            Target::Character => game
                .character(game.screen.player.unwrap_or(crate::Player::FIRST))
                .ok(),
            Target::Entity(e) => Some(e),
        };
        if let Some(entity) = target
            && let Ok(at) = game.get::<Transform2d>(entity)
        {
            camera.follow_position(
                [at.position.x.float(), at.position.y.float()],
                dt,
                entering || game.authority.state.cuts.contains(&entity),
            );
            game.screen.set_value(camera);
        }
    }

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
        let mut layout = self.display.witness();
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
        items["layout"] = layout["layout"].take();
        items["touch"] = layout["touch"].take();
        items["modal"] = json!(interface.modal());
        items["controls"] = json!(
            interface
                .controls()
                .map(|c| json!({"node":nodes.get(&c.id),"choice_key":c.key.map(|k|k.to_string()),"label":c.label,"detail":c.detail,"enabled":c.enabled}))
                .collect::<Vec<_>>()
        );
        items["text"] = json!(
            interface
                .submitted
                .iter()
                .flat_map(|g| &g.elements)
                .filter_map(|e| match e {
                    crate::frame::ui::Element::Text(text, _) => Some(text),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
        let world = game.runtime.read();
        let mut entities = Vec::new();
        crate::runtime::collect_entities(&world, &mut entities);
        let looks = game.screen.looks.borrow();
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
            let Ok(at) = game.get::<Transform2d>(entity) else {
                continue;
            };
            let pose = Pose2d::sample(at, None, 1.0, false, false);
            let prefab = game.dev_origin(&world, handle).and_then(|id| {
                game.authority
                    .program
                    .prefabs
                    .keys_and_names()
                    .find(|(k, _)| *k == id)
                    .map(|(_, n)| n)
            });
            let id = format!("{:032x}", entity.0);
            if let Ok(shape) = game.get::<Shape2d>(entity) {
                let size = [shape.size.x.float(), shape.size.y.float()];
                items[format!("shape/{id}")] = json!({"entity":id,"prefab":prefab,"position":pose.position,"turn":pose.turn,"shape":shape.dev_read(),"bounds":projection.bounds(pose,size,size.map(|v|v*0.5))});
            }
            if let Ok(sprite) = game.get::<Sprite>(entity) {
                let dressing = looks.dressing.get(&entity);
                if dressing.is_some_and(|d| d.hidden) {
                    continue;
                }
                let mut pose = pose;
                pose.scale *= dressing.and_then(|d| d.scale).unwrap_or(1.0);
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
                    frame.and_then(|f| self.assets.metrics.get(f.sheet).copied().flatten());
                let bounds = metrics.map(|(size, mut pivot, unit)| {
                    if flip {
                        pivot[0] = size[0] - pivot[0];
                    }
                    projection.bounds(pose, size.map(|v| v / unit), pivot.map(|v| v / unit))
                });
                items[format!("sprite/{id}")] = json!({"entity":id,"prefab":prefab,"position":pose.position,"turn":pose.turn,"scale":pose.scale,
                    "asset":format!("{:?}",sprite.asset),"frame":frame.map(|f|&f.name),"bounds":bounds, "flip":flip,
                    "flash":dressing.and_then(|d| d.flash_until).is_some_and(|end|end>game.screen.seconds), "layer":sprite.layer,
                    "tint":dressing.and_then(|d|d.tint).unwrap_or(sprite.tint).dev_read()});
            }
        }
        let program = &game.authority.program;
        let (tiles, _) = program.level(state.scene);
        for (piece, layer) in state.level.drawn_layers(tiles) {
            layer.visit(tiles,&program.content,|sheet,tile,at,size,top|{
                let pose=Pose2d{position:[at.x.float(),at.y.float()],scale:1.0,..Pose2d::default()};
                let size=size.float();
                items[format!("tile/{piece:?}/{:?}",pose.position)]=json!({"asset":sheet,"frame":tile,"top":top,"position":pose.position,"bounds":projection.bounds(pose,[size;2],[size*0.5;2])});
            });
        }
        for voice in game.screen.speaker.borrow().sounding() {
            items[format!("sound/{:032x}", voice.entity.0)] = json!({"sound":format!("{:?}",voice.sound),"volume":voice.volume,
                "pitch":voice.pitch,"held":voice.held,"at":voice.at.dev_read()});
        }
        items["sounds"]=json!(game.screen.speaker.borrow().played.iter().map(|s|json!({"sound":format!("{:?}",s.sound),"volume":s.volume,"at":s.at.dev_read()})).collect::<Vec<_>>());
        items["rumble"] = json!(
            crate::frame::pad::take_rumble(&game.screen.input.remap)
                .iter()
                .map(|p| json!({"strength":p.strength,"seconds":p.seconds}))
                .collect::<Vec<_>>()
        );
        items
    }
}
