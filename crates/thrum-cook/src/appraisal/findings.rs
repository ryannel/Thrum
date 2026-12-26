//! What will look wrong in a game, and what mends it.

use glam::Vec3;
use thrum_scenery::{Kind, Thing, Wish};

use super::{
    Appraisal, Finding, Seen, Wears,
    maps::Use,
    surface::{Opening, Shell},
};

/// Taller than this is not a thing one means to make, but a file in centimetres.
const HUGE: f32 = 30.0;
/// Smaller than this can hardly be seen.
const TINY: f32 = 0.02;
/// A model stands on the ground when it is this near to it, as a share of its height.
const STANDS: f32 = 0.02;
/// A model is beside its origin when that is further from the ground it covers than this share of
/// its size.
const BESIDE: f32 = 0.25;
/// A model is flat when it is thinner than this share of its size.
const FLAT: f32 = 1e-4;
/// How many pixels a picture is high on a large screen.
const PIXELS: f32 = 2160.0;
/// Texels along a metre that a player can see at most, with a thing held before the face.
const FINEST: f32 = 3860.0;
/// A picture has fewer texels than one for this many pixels when it looks coarse.
const COARSE: f32 = 6.0;
/// It has more than this many for a pixel when it is too large.
const LARGE: f32 = 2.0;

impl Seen<'_> {
    pub(super) fn findings(&self, own: &Appraisal, worn: &[(Wears, Use)]) -> Vec<Finding> {
        let mut found = Vec::new();
        found.extend(self.nowhere());
        found.extend(self.flat());
        let inside_out = self.sides(&mut found);
        self.normals(inside_out, &mut found);
        self.openings(&mut found);
        // A level is as large as it is, and stands where its file puts it.
        if own.level.is_none() {
            found.extend(self.scale(own));
            found.extend(self.stands(own));
            found.extend(Self::beside(own));
        }
        found.extend(self.metal(worn));
        for (wears, used) in worn {
            Self::pictures(own, wears, used, &mut found);
        }
        self.clips_and_bones(own, &mut found);
        found.extend(Self::solid(own));
        found.extend(self.far());
        let notes = &self.model.notes;
        found.extend(notes.iter().map(|note| {
            let (what, mend) = note.split_once("; ").unwrap_or((note, ""));
            Finding {
                about: "left-out",
                fault: false,
                what: sentence(what),
                mend: sentence(mend),
                at: None,
            }
        }));
        found.sort_by_key(|finding| !finding.fault);
        found
    }

    /// Leaves and grates are cut out of flat triangles by their picture, and stop what flies at them
    /// all the same.
    fn solid(own: &Appraisal) -> Option<Finding> {
        let cut = own.materials.iter().find(|own| own.cut_out)?;
        let looks = |solid: &super::Solidity| matches!(solid.by, "triangles" | "fewer");
        let level = own.level.iter().flat_map(|level| &level.models);
        let mut solids = own.solid.iter().chain(level.map(|model| &model.solid));
        solids.any(looks).then(|| Finding {
            about: "cut-out-solid",
            fault: false,
            what: format!(
                "What its picture cuts out of {:?} is solid too: a body and a ray meet the whole \
                 triangle.",
                cut.name
            ),
            mend: "Where that matters, as for leaves, give the object a property `solid` that is \
                   false, or a shape of its own named after it, such as UCX_Tree."
                .into(),
            at: None,
        })
    }

    /// An object of a level that the rules of a game cannot meet, which the scene is refused for.
    fn far(&self) -> Option<Finding> {
        #[expect(clippy::cast_precision_loss, reason = "a power of two")]
        const FARTHEST: f32 = thrum_sim3d::DOMAIN_BOUND as f32;
        let level = &self.model.level.as_ref()?.level;
        let met = |thing: &&Thing| matches!(&thing.kind, Kind::Model { solid, .. } if *solid != Wish::Nothing);
        let far = level.things.iter().filter(met);
        let far: Vec<_> = far
            .map(|thing| (thing, level.reach(thing)))
            .filter(|(_, reach)| *reach > FARTHEST)
            .collect();
        let (first, reach) = far.first()?;
        let others = match far.len() - 1 {
            0 => String::new(),
            1 => ", and so does another".to_owned(),
            more => format!(", and so do {more} more"),
        };
        Some(Finding {
            about: "far",
            fault: true,
            what: format!(
                "'{}' reaches {:.0} m from the origin{others}, and the rules of a game reach \
                 {FARTHEST} m.",
                first.name,
                reach.ceil()
            ),
            mend: "Move it nearer or make it smaller. If it is only scenery, say .look_only(..) of it \
                   in the scene, or leave it out."
                .into(),
            at: None,
        })
    }

    fn nowhere(&self) -> Option<Finding> {
        let many = self.surface.nowhere;
        (many > 0).then(|| Finding {
            about: "no-number",
            fault: true,
            what: format!(
                "{} a corner whose place is not a number, or is endless, so it is not there.",
                count(many, "triangle has", "triangles have")
            ),
            mend: "Whatever moved those vertices divided by zero, as a modifier or a script does with \
                   an edge of no length. Merge the vertices by distance before it, and export again."
                .into(),
            at: None,
        })
    }

    /// A closed thing that was scaled to nothing on one side. A leaf of two sides is meant to be so.
    fn flat(&self) -> Option<Finding> {
        let size = self.surface.size();
        let thin = size.min_element() <= size.max_element() * FLAT;
        let shells = &self.surface.shells;
        let closed = shells.iter().all(|shell| shell.openings.is_empty());
        (thin && closed && self.surface.triangles.len() > 4).then(|| Finding {
            about: "flat",
            fault: false,
            what: format!("It is flat: {}.", measure(size)),
            mend:
                "If it should be solid, its scale is 0 on one axis. Set that to 1 and export again."
                    .into(),
            at: None,
        })
    }

    fn scale(&self, own: &Appraisal) -> Option<Finding> {
        let size = self.surface.size();
        let most = size.max_element();
        let stands = !own.body.is_empty() || own.bones > 0;
        if most > HUGE {
            return Some(Finding {
                about: "scale",
                fault: stands,
                what: format!(
                    "It is {}. A file in centimetres makes a model a hundred times too large.",
                    measure(size)
                ),
                mend: format!(
                    "If it should be {}, apply a scale of 0.01 and export in metres, or give it its \
                     height with .height(metres).",
                    measure(size * 0.01)
                ),
                at: None,
            });
        }
        (most < TINY).then(|| Finding {
            about: "scale",
            fault: stands,
            what: format!("It is only {}.", measure(size)),
            mend: format!(
                "Export it in metres. If it should be {}, its scale is a hundredth of what it was.",
                measure(size * 100.0)
            ),
            at: None,
        })
    }

    /// Says what is inside out, and gives how much of the surface that is.
    fn sides(&self, found: &mut Vec<Finding>) -> f32 {
        let surface = self.surface;
        // Triangles that face inwards, with their area.
        let mut wrong = Vec::new();
        let mut add = |triangles: &mut dyn Iterator<Item = u32>| {
            let triangles: Vec<_> = triangles.filter(|own| !self.is_two_sided(*own)).collect();
            let area = self.area(&triangles);
            if area > 0.0 {
                wrong.push((triangles, area));
            }
        };
        // The inner wall of a bowl faces what the bowl holds.
        let lines = |index: usize| surface.is_inside(surface.shells[index].middle(), index);
        let mut mixed = vec![false; surface.shells.len()];
        if !surface.mixed.is_empty() {
            let mut shell_of = vec![0; surface.triangles.len()];
            for (index, shell) in surface.shells.iter().enumerate() {
                for triangle in &shell.triangles {
                    shell_of[*triangle as usize] = index;
                }
            }
            for piece in &surface.mixed {
                let shell = shell_of[piece.sides[0][0] as usize];
                mixed[shell] = true;
                let area = [0, 1].map(|side| self.area(&piece.sides[side]));
                let smaller = usize::from(area[1] < area[0]);
                let side = piece.inwards.filter(|_| !lines(shell)).unwrap_or(smaller);
                add(&mut piece.sides[side].iter().copied());
            }
        }
        for (index, shell) in surface.shells.iter().enumerate() {
            if !mixed[index] && shell.inside_out() && !lines(index) {
                add(&mut shell.triangles.iter().copied());
            }
        }
        let whole: f32 = surface.shells.iter().map(|shell| shell.area).sum();
        let share = wrong.iter().map(|(_, area)| area).sum::<f32>() / whole.max(f32::MIN_POSITIVE);
        let worst = wrong.iter().max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((worst, area)) = worst.filter(|_| share > 0.001) {
            // The triangle that is nearest to the middle of them all.
            let triangle = |own: &u32| &surface.triangles[*own as usize];
            let middles = worst.iter().map(triangle);
            let middle = middles.map(|own| own.middle() * own.area()).sum::<Vec3>() / *area;
            let off = |own: &u32| triangle(own).middle().distance_squared(middle);
            let nearest = worst.iter().min_by(|a, b| off(a).total_cmp(&off(b)));
            let nearest = triangle(nearest.unwrap_or(&worst[0]));
            let which = self.drawn_by(nearest.part);
            let how = if share > 0.99 {
                "The whole model is".to_owned()
            } else {
                format!(
                    "{:.0}% of it, most of all in {which}, is",
                    (share * 100.0).max(1.0)
                )
            };
            found.push(Finding {
                about: "inside-out",
                fault: true,
                what: format!(
                    "{how} inside out: its triangles face inwards, so one looks through the front \
                     and sees the back."
                ),
                mend:
                    "In Blender select the mesh in Edit Mode and use Mesh > Normals > Recalculate \
                       Outside; apply a negative scale before exporting. Only a room that is seen \
                       from inside is meant to be so."
                        .into(),
                at: Some(nearest.middle().to_array()),
            });
        }
        share
    }

    fn area(&self, triangles: &[u32]) -> f32 {
        let area = |own: &u32| self.surface.triangles[*own as usize].area();
        triangles.iter().map(area).sum()
    }

    /// What is wrong with the normals, when `inside_out` is the share of the surface that is.
    fn normals(&self, inside_out: f32, found: &mut Vec<Finding>) {
        let without: Vec<_> = (0..)
            .zip(self.parts)
            .filter(|(_, part)| !part.own_normals)
            .map(|(index, _)| self.drawn_by(index))
            .collect();
        if let Some(first) = without.first() {
            let which = if without.len() == self.parts.len() {
                "It has".to_owned()
            } else {
                format!("{first} and {} more have", without.len() - 1)
            };
            found.push(Finding {
                about: "no-normals",
                fault: true,
                what: format!(
                    "{which} no normals, so every edge is lit as if it were round, a box's too."
                ),
                mend: "Export normals: in Blender's glTF exporter tick Data > Mesh > Normals."
                    .into(),
                at: None,
            });
            return;
        }
        let turned = self.surface.turned;
        // The normals of a triangle that is inside out may be right.
        if turned.amount > 0.01 && turned.amount > inside_out * 1.1 {
            found.push(Finding {
                about: "normals-turned",
                fault: true,
                what: format!(
                    "The normals of {:.0}% of its surface point into it, so the Sun lights the side \
                     that is turned away from it.",
                    turned.amount * 100.0
                ),
                mend: "In Blender clear the custom split normals (Object Data > Geometry Data) and \
                       recalculate them outside."
                    .into(),
                at: turned.at.map(|at| at.to_array()),
            });
        }
        let broken = self.surface.broken;
        let size = self.surface.size().max_element();
        if broken.amount > size * 0.05 {
            found.push(Finding {
                about: "seam",
                fault: false,
                what: format!(
                    "A line shows in the light along {}, where the surface goes on and its normals \
                     do not.",
                    length(broken.amount)
                ),
                mend: "Merge the vertices by distance where the parts meet, and shade smooth; if the \
                       parts must stay apart, copy the normals across with a Data Transfer modifier."
                    .into(),
                at: broken.at.map(|at| at.to_array()),
            });
        }
    }

    /// Whether the material of a triangle draws its back.
    fn is_two_sided(&self, triangle: u32) -> bool {
        let part = self.surface.triangles[triangle as usize].part as usize;
        self.model.double_sided(self.parts[part].material)
    }

    /// The largest of some openings, and what draws its shell.
    fn worst<'o>(&self, of: &[(&'o Opening, &Shell)]) -> Option<(&'o Opening, String)> {
        let (opening, shell) = of.iter().max_by(|a, b| a.0.rim.total_cmp(&b.0.rim))?;
        let part = self.surface.triangles[shell.triangles[0] as usize].part;
        Some((opening, self.drawn_by(part)))
    }

    fn openings(&self, found: &mut Vec<Finding>) {
        let surface = self.surface;
        let size = surface.size().max_element();
        let floor = surface.low.y + size * 0.01;
        let (mut holes, mut cracks) = (Vec::new(), Vec::new());
        // Those that lie and face up, as the ground does, are seen from above alone.
        let (mut sheets, mut ground) = (Vec::new(), Vec::new());
        for (index, shell) in surface.shells.iter().enumerate() {
            let sheet = shell.is_sheet();
            for opening in &shell.openings {
                if opening.beside > 0.5 {
                    cracks.push((opening, shell));
                } else if self.is_two_sided(shell.triangles[0])
                    || opening.top <= floor
                    || (sheet && surface.is_backed(index))
                    || surface.is_hidden(opening, index)
                {
                    // Its back is drawn, it stands on the hole, or the hole is out of sight.
                } else if sheet && shell.out.y > 0.7 * shell.out.length() {
                    ground.push((opening, shell));
                } else if sheet {
                    sheets.push((opening, shell));
                } else {
                    holes.push((opening, shell));
                }
            }
        }
        if let Some((opening, which)) = self.worst(&cracks) {
            let gap = opening.gap;
            let whole: f32 = cracks.iter().map(|(opening, _)| opening.rim).sum();
            found.push(Finding {
                about: "crack",
                fault: true,
                what: format!(
                    "Edges lie side by side and are not joined along {}, most of all in {which}: \
                     light and sky show through a gap of {}.",
                    length(whole),
                    length(gap)
                ),
                mend:
                    "Merge the vertices by distance (Mesh > Merge > By Distance), with a distance \
                       of a few millimetres."
                        .into(),
                at: Some(opening.middle.to_array()),
            });
        }
        if let Some((opening, which)) = self.worst(&holes) {
            found.push(Finding {
                about: "hole",
                fault: false,
                what: format!(
                    "{} open: {which} has a hole of {} round. One sees through it to nothing, and \
                     its shadow is thinner than it.",
                    count(holes.len(), "place is", "places are"),
                    length(opening.rim)
                ),
                mend:
                    "Close it with a face (select the rim, then F), tuck it into another part, or \
                       make its material double-sided."
                        .into(),
                at: Some(opening.middle.to_array()),
            });
        }
        let standing = !sheets.is_empty();
        let sheets = if standing { sheets } else { ground };
        if let Some((opening, which)) = self.worst(&sheets) {
            found.push(Finding {
                about: "sheet",
                fault: standing,
                what: format!(
                    "{} one side only, the largest {which}: from {} it is not there, and it casts no \
                     shadow while the Sun is there.",
                    count(sheets.len(), "sheet has", "sheets have"),
                    if standing { "behind" } else { "below" }
                ),
                mend:
                    "Make its material double-sided (in Blender untick Backface Culling), or give \
                       the sheet a thickness."
                        .into(),
                at: Some(opening.middle.to_array()),
            });
        }
    }

    /// Whether it stands on the ground of its file.
    fn stands(&self, own: &Appraisal) -> Option<Finding> {
        let size = self.surface.size();
        let has_legs = own.body.iter().any(|part| part.part == "leg");
        // A walker's idle says how it stands: its file may rest in any pose.
        let idle = own.clips.iter().find(|clip| clip.used_as == "idle");
        let low = idle.map_or(own.low[1], |clip| clip.lowest);
        let off = low / size.y.max(f32::MIN_POSITIVE);
        if off.abs() <= STANDS {
            return None;
        }
        let walks = idle.is_some() && own.cannot_walk.is_none();
        let meant = |clip: &super::Plays| {
            clip.used_as == "gait" || crate::figure::words(&clip.name) == ["idle"]
        };
        // A bird that only flies and swims has its origin where its maker holds it.
        let stands = has_legs && (own.clips.is_empty() || own.clips.iter().any(meant));
        let ground = under(own.low, own.high);
        let (off, side) = (length(low.abs()), if low > 0.0 { "over" } else { "under" });
        let (what, mend) = if stands {
            let when = if idle.is_some() { " in its idle" } else { "" };
            let what = format!("Its feet are {off} {side} the ground{when}.");
            let mend = if walks {
                "A Figure puts them on the ground by itself. For the clip on its own, move the hips \
                 in it."
            } else {
                "Move the armature so that its soles are at height 0, apply its location, and export \
                 again."
            };
            (what, mend)
        } else {
            let middle = (low + size.y * 0.5).abs() < size.y * 0.1;
            let what = if middle {
                "Its origin is in its middle, so half of it is under the ground it is placed on."
                    .into()
            } else {
                format!("Its lowest point is {off} {side} its origin, which is put on the ground.")
            };
            let mend = "If it stands on the ground, put its origin under it. A thing that is held or \
                        hangs keeps its origin where it is held.";
            (what, mend)
        };
        Some(Finding {
            about: "off-the-ground",
            fault: stands && !walks,
            what,
            mend: mend.into(),
            at: Some([ground[0], low, ground[1]]),
        })
    }

    /// Whether its origin is off to its side.
    fn beside(own: &Appraisal) -> Option<Finding> {
        let (low, high) = own.stood();
        let ground = under(low, high);
        let size = (Vec3::from(high) - Vec3::from(low)).max_element();
        if ground[0].hypot(ground[1]) <= size * BESIDE {
            return None;
        }
        let [x, z] = [0, 2].map(|axis| f32::midpoint(low[axis], high[axis]));
        let along = |off: f32, axis: &str| {
            let side = if off < 0.0 { '-' } else { '+' };
            format!("{} to {side}{axis}", length(off.abs()))
        };
        Some(Finding {
            about: "beside-its-origin",
            fault: own.body.iter().any(|part| part.part == "leg"),
            what: format!(
                "Its middle is {} from its origin, {} and {}. A game puts the origin where the model \
                 is placed and turns the model round it.",
                length(x.hypot(z)),
                along(x, "x"),
                along(z, "z")
            ),
            mend:
                "Move it over the world's origin, apply its location (in Blender Object > Apply > \
                   Location) and export again. A piece of a set that shares one origin may stay."
                    .into(),
            at: Some([ground[0], low[1], ground[1]]),
        })
    }

    fn metal(&self, worn: &[(Wears, Use)]) -> Option<Finding> {
        let bare = |wears: &Wears| {
            wears.metalness > 0.5 && !wears.maps.iter().any(|map| map.role == "surface")
        };
        let bare: Vec<_> = worn
            .iter()
            .filter(|(wears, _)| bare(wears))
            .map(|(wears, _)| name_of(wears))
            .collect();
        let named = bare.first()?;
        let more = match bare.len() {
            1 => " is".to_owned(),
            many => format!(" and {} more are", many - 1),
        };
        let file = self.document.materials().len() > 0;
        Some(Finding {
            about: "metal",
            fault: !file,
            what: format!(
                "{}{more} bare metal, which shows the sky instead of a colour of its own and is dark \
                 at night.",
                sentence_start(named)
            ),
            mend: if file {
                "Unless it is metal, set Metallic to 0 in its Principled BSDF."
            } else {
                "The file has no material, and glTF's own is metal. Give the mesh one, with Metallic \
                 at 0."
            }
            .into(),
            at: None,
        })
    }

    fn pictures(own: &Appraisal, wears: &Wears, used: &Use, found: &mut Vec<Finding>) {
        let name = name_of(wears);
        if wears.maps.is_empty() {
            return;
        }
        if used.no_place {
            found.push(Finding {
                about: "no-uv",
                fault: true,
                what: format!(
                    "{} has pictures, and its mesh does not say where they lie, so one texel covers \
                     it all.",
                    sentence_start(&name)
                ),
                mend: "Unwrap the mesh (UV > Smart UV Project) and export UVs.".into(),
                at: None,
            });
            return;
        }
        let size = Vec3::from(own.high) - Vec3::from(own.low);
        let needed = (PIXELS / size.max_element().clamp(0.01, 2.0)).min(FINEST);
        let coarse = wears
            .maps
            .iter()
            .filter(|map| map.role == "colour")
            .find_map(|map| Some((map, map.per_metre.filter(|fine| *fine * COARSE < needed)?)));
        if let Some((map, fine)) = coarse {
            found.push(Finding {
                about: "coarse-picture",
                fault: false,
                what: format!(
                    "The {} x {} picture of {name} has {fine:.0} texels to a metre: each is {} wide \
                     and shows as a square close to.",
                    map.size[0],
                    map.size[1],
                    length(1.0 / fine)
                ),
                mend: format!(
                    "Give it about {:.0} texels to a metre: a picture of {}, or less unused room \
                     between its islands.",
                    needed / 3.0,
                    side(map.size[0].max(map.size[1]) as f32 * needed / 3.0 / fine)
                ),
                at: None,
            });
        }
        let large: Vec<_> = wears
            .maps
            .iter()
            .filter(|map| map.size[0].max(map.size[1]) >= 1024)
            .filter_map(|map| {
                let fine = map.per_metre.filter(|fine| *fine > FINEST * LARGE)?;
                Some((map, fine))
            })
            .collect();
        if let Some((map, fine)) = large.first() {
            let most = map.size[0].max(map.size[1]) as f32;
            found.push(Finding {
                about: "large-picture",
                fault: false,
                what: format!(
                    "{} {fine:.0} texels to a metre, which no player gets near enough to see. The \
                     memory is taken all the same.",
                    count(
                        large.len(),
                        &format!("picture of {name} has"),
                        &format!("pictures of {name} have")
                    ),
                ),
                mend: format!("Export at {} and look again.", side(most * FINEST / fine)),
                at: None,
            });
        }
    }

    fn clips_and_bones(&self, own: &Appraisal, found: &mut Vec<Finding>) {
        for clip in &own.clips {
            let goes_on = matches!(&*clip.used_as, "idle" | "gait" | "back" | "fall");
            let says = crate::figure::words(&clip.name);
            let loop_named = clip.name.to_lowercase().contains("loop");
            if clip.loops || !(goes_on || loop_named || says == ["idle"]) {
                continue;
            }
            found.push(Finding {
                about: "does-not-loop",
                fault: true,
                what: format!(
                    "The clip '{}' is played over and over, and its last pose is not its first: it \
                     jumps every {:.2} s.",
                    clip.name, clip.seconds
                ),
                mend: "Copy the first keyframe to the end of the clip.".into(),
                at: None,
            });
        }
        if let Some(why) = &own.cannot_walk {
            found.push(Finding {
                about: "cannot-walk",
                fault: true,
                what: format!("A Figure cannot walk it: {why}."),
                mend: "`thrum docs figures` says what a model needs, and \
                       `thrum figure` shows what each clip was taken for."
                    .into(),
                at: None,
            });
        }
        let gaits = self.posed.and_then(|posed| posed.gaits.as_ref());
        for note in gaits.iter().flat_map(|gaits| &gaits.notes) {
            found.push(Finding {
                about: "left-out",
                fault: false,
                what: sentence(note),
                mend: "`thrum figure` shows what each clip is used for.".into(),
                at: None,
            });
        }
    }
}

/// The place of the ground that a box covers which is nearest to the origin.
fn under(low: [f32; 3], high: [f32; 3]) -> [f32; 2] {
    [0, 2].map(|axis| 0.0_f32.max(low[axis]).min(high[axis]))
}

fn name_of(wears: &Wears) -> String {
    if wears.name.is_empty() {
        "its material".to_owned()
    } else {
        format!("the material '{}'", wears.name)
    }
}

fn count(many: usize, one: &str, more: &str) -> String {
    format!("{many} {}", if many == 1 { one } else { more })
}

/// The next power of two for a picture's side.
fn side(texels: f32) -> String {
    let sides = [16, 32, 64, 128, 256, 512, 1024, 2048, 4096];
    let side = sides
        .into_iter()
        .find(|side| *side as f32 >= texels)
        .unwrap_or(8192);
    format!("{side} x {side}")
}

/// A length as one says it: `1.80 m`, `12 cm` or `3 mm`.
fn length(metres: f32) -> String {
    match metres {
        metres if metres >= 1.0 => format!("{metres:.2} m"),
        metres if metres >= 0.02 => format!("{:.0} cm", metres * 100.0),
        metres => format!("{:.1} mm", metres * 1000.0),
    }
}

fn measure(size: Vec3) -> String {
    format!(
        "{} wide, {} high and {} deep",
        length(size.x),
        length(size.y),
        length(size.z)
    )
}

fn sentence_start(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters
        .next()
        .map(|letter| letter.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

fn sentence(words: &str) -> String {
    let mut words = sentence_start(words.trim());
    if !words.is_empty() && !words.ends_with('.') {
        words.push('.');
    }
    words
}
