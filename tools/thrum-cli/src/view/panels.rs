//! Which pictures a sheet has: where each is taken from, under what light, and what stands in it.
//!
//! The viewer only draws what it is told here, so all that is decided about a picture is a sum.

use std::fmt::{self, Write as _};

use thrum_cook::{Appraisal, Plays};

/// The size every picture is drawn at, that of a player's screen.
pub(super) const DRAWN: [u32; 2] = [1920, 1080];
/// How many ticks each picture is drawn for, so that light and edges settle. The last is kept.
pub(super) const TICKS: usize = 14;
/// How wide a sheet is, in pixels.
pub(super) const WIDE: u32 = 1600;
/// The room between two pictures of a sheet.
pub(super) const GAP: u32 = 8;
/// How high the line of words under a picture is, for one that has it.
pub(super) const UNDER: u32 = 26;
/// How many clips a sheet shows. The words list them all.
const MOST_CLIPS: usize = 12;
/// How many poses of a clip.
const POSES: usize = 8;
/// A player's view, in degrees from its bottom to its top.
const PLAYER: f32 = 50.0;
/// A long lens, under which things that stand in a row have one size.
const LONG: f32 = 12.0;
/// The engine's lamps reach 128 metres, which does not light what is larger than this.
const LIT: f32 = 60.0;
/// The height of somebody, in metres.
const PERSON: f32 = 1.8;

type Point = [f32; 3];

/// One picture and where it goes.
#[derive(Clone, Debug)]
pub(super) struct Panel {
    /// What is written over it.
    pub(super) title: String,
    /// Where on the sheet: left, top, width and height.
    pub(super) place: [u32; 4],
    /// The part of the drawn picture that is shown, about its middle.
    pub(super) cut: [u32; 2],
    pub(super) eye: Point,
    pub(super) target: Point,
    fov: f32,
    light: Light,
    clay: bool,
    copies: Vec<Copied>,
    /// What is solid of the model: where it stands, or as a body that moves.
    solid: Option<(Copied, bool)>,
    people: Vec<Point>,
    rules: Vec<Rule>,
    /// Words under the copies, each with its place over the picture's width.
    pub(super) under: Vec<(f32, String)>,
}

/// The Sun's height and bearing, how much of the Moon shines, and whether a lamp stands there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Light(f32, f32, f32, bool);

const NOON: Light = Light(58.0, 40.0, 1.0, false);
const LOW: Light = Light(7.0, 75.0, 1.0, false);
const DUSK: Light = Light(-3.0, 290.0, 1.0, false);
const LAMP: Light = Light(-40.0, 290.0, 0.05, true);

#[derive(Clone, Copy, Debug)]
struct Copied {
    at: Point,
    turn: f32,
    clip: Option<usize>,
    moment: f32,
}

#[derive(Clone, Copy, Debug)]
struct Rule {
    at: Point,
    stripe: f32,
    stripes: f32,
}

/// Every picture of a sheet, and how high it is.
pub(super) struct Sheet {
    pub(super) panels: Vec<Panel>,
    pub(super) high: u32,
    pub(super) subject: String,
    /// The findings that are marked, each by its number from 1 and its place on the clay.
    pub(super) marks: Vec<(usize, [f32; 2])>,
    /// The panel of clay that they are marked on.
    pub(super) marked: usize,
    /// What a level's marks, lamps and cameras are called, each with its place on the last panel.
    pub(super) names: Vec<(String, [f32; 2])>,
}

/// A model that stands ready: turned to its front, on the ground.
struct Stand<'m> {
    model: &'m Appraisal,
    turn: f32,
    walks: bool,
    lift: f32,
    /// Its box once it is turned and lifted.
    low: Point,
    high: Point,
}

/// Degrees that turn an axis of the file to -z.
fn turn(way: &str) -> f32 {
    match way {
        "+z" => 180.0,
        "+x" => 90.0,
        "-x" => -90.0,
        _ => 0.0,
    }
}

/// `point` turned about the upright by a whole number of quarters.
fn turned(point: Point, degrees: f32) -> Point {
    let [x, y, z] = point;
    let (sin, cos) = degrees.to_radians().sin_cos();
    [x * cos + z * sin, y, z * cos - x * sin]
}

fn middle(low: Point, high: Point) -> Point {
    std::array::from_fn(|axis| f32::midpoint(low[axis], high[axis]))
}

/// The box round `low` and `high` once they are turned.
fn turned_box(low: Point, high: Point, degrees: f32) -> (Point, Point) {
    let corners = [
        low,
        [high[0], low[1], low[2]],
        [low[0], low[1], high[2]],
        high,
    ];
    let corners = corners.map(|corner| turned(corner, degrees));
    let end = |fold: fn(f32, f32) -> f32| -> Point {
        std::array::from_fn(|axis| {
            let ends = corners.iter().map(|corner| corner[axis]);
            ends.reduce(fold).unwrap_or_default()
        })
    };
    (end(f32::min), end(f32::max))
}

impl<'m> Stand<'m> {
    fn new(model: &'m Appraisal) -> Self {
        let turn = turn(model.faces.way);
        let (mut low, mut high) = turned_box(model.low, model.high, turn);
        let legs = model.body.iter().any(|part| part.part == "leg");
        let goes = |clip: &Plays| matches!(&*clip.used_as, "idle" | "gait");
        let walks = legs && (model.clips.is_empty() || model.clips.iter().any(goes));
        // What stands on legs is shown where its file puts it, over the ground or in it. Anything else
        // is held, flies or lies somewhere, and is put on the ground.
        let lift = if walks { 0.0 } else { -low[1] };
        low[1] += lift;
        high[1] += lift;
        Self {
            model,
            turn,
            walks,
            lift,
            low,
            high,
        }
    }

    fn size(&self) -> Point {
        std::array::from_fn(|axis| self.high[axis] - self.low[axis])
    }

    /// Its longest side.
    fn most(&self) -> f32 {
        self.size().into_iter().fold(0.001, f32::max)
    }

    /// Where a point of the file is on a copy whose middle is over the origin.
    fn standing(&self, point: Point) -> Point {
        let own = turned(point, self.turn);
        let to = self.copy([0.0; 3], 0.0).at;
        std::array::from_fn(|axis| own[axis] + to[axis])
    }

    /// A copy whose middle is at `x`, turned by `more` from its front.
    fn copy(&self, at: Point, more: f32) -> Copied {
        let middle = turned(middle(self.low, self.high), more);
        Copied {
            at: [at[0] - middle[0], at[1] + self.lift, at[2] - middle[2]],
            turn: self.turn + more,
            clip: None,
            moment: 0.0,
        }
    }
}

/// The way from the front of a model that stands towards `-z`: `round` degrees to its right and `up`
/// from the level.
fn way(round: f32, up: f32) -> Point {
    let (round, up) = (round.to_radians(), up.to_radians());
    [round.sin() * up.cos(), up.sin(), -round.cos() * up.cos()]
}

/// A camera that sees the box `low` to `high` whole from `way`, in a picture of this shape and view.
fn around(low: Point, high: Point, way: Point, fov: f32, cut: [u32; 2]) -> (Point, Point) {
    let target = middle(low, high);
    // The view that the cut has is a part of the whole picture's.
    let slope = (fov.to_radians() / 2.0).tan() / DRAWN[1] as f32;
    let [across, upright] = cut.map(|side| slope * side as f32 * 0.92);
    let level = way[0].hypot(way[2]).max(1e-4);
    let right = [-way[2] / level, 0.0, way[0] / level];
    let up = [-way[0] * way[1] / level, level, -way[2] * way[1] / level];
    let dot = |a: Point, b: Point| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut away = 0.0_f32;
    for corner in 0..8 {
        let end = |axis: usize| {
            let end = if corner >> axis & 1 == 0 { low } else { high };
            end[axis] - target[axis]
        };
        let corner = [end(0), end(1), end(2)];
        let side = (dot(corner, right).abs() / across).max(dot(corner, up).abs() / upright);
        away = away.max(side + dot(corner, way));
    }
    let eye = std::array::from_fn(|axis| target[axis] + way[axis] * away);
    (eye, target)
}

/// Where `point` is on a picture taken from `eye`, in pixels from its middle, right and down.
pub(super) fn projected(panel: &Panel, point: Point) -> [f32; 2] {
    let less = |a: Point, b: Point| -> Point { std::array::from_fn(|axis| a[axis] - b[axis]) };
    let dot = |a: Point, b: Point| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let back = less(panel.eye, panel.target);
    let far = dot(back, back).sqrt().max(1e-6);
    let back = back.map(|axis| axis / far);
    let level = back[0].hypot(back[2]).max(1e-4);
    let right = [back[2] / level, 0.0, -back[0] / level];
    let up = [
        -back[0] * back[1] / level,
        level,
        -back[2] * back[1] / level,
    ];
    let to = less(point, panel.eye);
    let ahead = -dot(to, back);
    let pixels = DRAWN[1] as f32 / 2.0 / (panel.fov.to_radians() / 2.0).tan();
    [
        dot(to, right) / ahead * pixels,
        -dot(to, up) / ahead * pixels,
    ]
}

/// Lays pictures out from left to right and from the top down.
struct Layout {
    panels: Vec<Panel>,
    top: u32,
}

impl Layout {
    fn row(&mut self, high: u32, wide: &[u32], mut of: impl FnMut(usize, [u32; 2]) -> Panel) {
        let (mut left, mut under) = (0, 0);
        for (index, wide) in wide.iter().enumerate() {
            let mut panel = of(index, [*wide, high]);
            panel.place = [left, self.top, *wide, high];
            if !panel.under.is_empty() {
                under = UNDER;
            }
            self.panels.push(panel);
            left += wide + GAP;
        }
        self.top += high + under + GAP;
    }
}

/// The largest part of a drawn picture that has the shape of its place.
fn cut([wide, high]: [u32; 2]) -> [u32; 2] {
    let [across, upright] = DRAWN;
    if across * high > upright * wide {
        [upright * wide / high, upright]
    } else {
        [across, across * high / wide]
    }
}

pub(super) fn sheet(name: &str, model: &Appraisal, top: u32) -> Result<Sheet, fmt::Error> {
    let stand = Stand::new(model);
    let mut layout = Layout {
        panels: Vec::new(),
        top,
    };
    let four = (WIDE - 3 * GAP) / 4;
    let lamp = if stand.most() < LIT {
        "night, by a lamp"
    } else {
        "night, too large for a lamp"
    };
    let lights = [
        ("noon", NOON),
        ("a low Sun", LOW),
        ("dusk, the Sun just set", DUSK),
        (lamp, LAMP),
    ];
    layout.row(four, &[four; 4], |index, place| {
        let (title, light) = lights[index];
        whole(&stand, title, light, place)
    });
    let marked;
    if let Some(level) = &model.level {
        // Nobody holds a place or sees it from its four sides. Its own cameras see it as a player will.
        let cameras = &level.cameras[..level.cameras.len().min(3)];
        if !cameras.is_empty() {
            let wide = part(cameras.len());
            layout.row(wide * 9 / 16, &vec![wide; cameras.len()], |index, place| {
                seen(&stand, &cameras[index], place)
            });
        }
        let half = (WIDE - GAP) / 2;
        marked = layout.panels.len() + 1;
        layout.row(500, &[half, half], |index, place| match index {
            0 => close(&stand, place),
            _ => clay(&stand, place),
        });
    } else {
        let beside_wide = 330;
        layout.row(
            330,
            &[WIDE - GAP - beside_wide, beside_wide],
            |index, place| match index {
                0 => sides(&stand, place),
                _ => beside(&stand, place),
            },
        );
        let far = 296;
        let half = (WIDE - 2 * far - 3 * GAP) / 2;
        marked = layout.panels.len() + 1;
        layout.row(420, &[half, half, far, far], |index, place| match index {
            0 => close(&stand, place),
            1 => clay(&stand, place),
            2 => away(&stand, 160.0, place),
            _ => away(&stand, 40.0, place),
        });
    }
    let shapes = usize::from(model.shapes[0].is_some()) + usize::from(model.shapes[1].is_some());
    if shapes > 0 {
        let wide = part(shapes);
        let high = if shapes == 1 { 900 } else { 360 };
        layout.row(high, &vec![wide; shapes], |index, place| {
            let moves = index == 1 || model.shapes[0].is_none();
            solid(&stand, moves, place)
        });
    }
    let names = layout.panels.last().map_or_else(Vec::new, |panel| {
        let level = model.level.iter();
        let named = level.flat_map(|level| {
            let marks = level.marks.iter().map(|own| (&own.name, own.at));
            let lamps = level.lamps.iter().map(|own| (&own.name, own.at));
            let cameras = level.cameras.iter().map(|own| (&own.name, own.at));
            marks.chain(lamps).chain(cameras)
        });
        let on = |at: Point| projected(panel, stand.standing(at));
        named.map(|(name, at)| (one_line(name), on(at))).collect()
    });
    let shown = model.clips.len().min(MOST_CLIPS);
    // Many clips share the room that a few have for themselves.
    let high = if shown > 6 { 160 } else { 210 };
    for index in 0..shown {
        layout.row(high, &[WIDE], |_, place| poses(&stand, index, place));
    }
    let marks = (1..)
        .zip(&model.findings)
        .filter_map(|(number, finding)| {
            let mut at = turned(finding.at?, stand.turn);
            at[1] += stand.lift;
            Some((number, projected(&layout.panels[marked], at)))
        })
        .collect();
    let subject = subject(name, &stand, &layout.panels)?;
    Ok(Sheet {
        high: layout.top - GAP,
        panels: layout.panels,
        subject,
        marks,
        marked,
        names,
    })
}

fn panel(title: impl Into<String>, camera: (Point, Point), fov: f32, cut: [u32; 2]) -> Panel {
    Panel {
        title: title.into(),
        place: [0; 4],
        cut,
        eye: camera.0,
        target: camera.1,
        fov,
        light: NOON,
        clay: false,
        copies: Vec::new(),
        solid: None,
        people: Vec::new(),
        rules: Vec::new(),
        under: Vec::new(),
    }
}

/// How wide one of a few panels in a row is.
fn part(many: usize) -> u32 {
    let many = u32::try_from(many.max(1)).expect("a few panels");
    (WIDE - GAP * (many - 1)) / many
}

/// The model from its front and a little to its side.
fn whole(stand: &Stand<'_>, title: &str, light: Light, place: [u32; 2]) -> Panel {
    let cut = cut(place);
    let copy = stand.copy([0.0; 3], 0.0);
    let (low, high) = centred(stand, 0.0);
    let camera = around(low, high, way(35.0, 14.0), 30.0, cut);
    Panel {
        light,
        copies: vec![copy],
        ..panel(title, camera, 30.0, cut)
    }
}

/// The box of a copy whose middle is over the origin, turned by `more`.
fn centred(stand: &Stand<'_>, more: f32) -> (Point, Point) {
    let (low, high) = turned_box(stand.low, stand.high, more);
    let [x, _, z] = middle(low, high);
    (
        [low[0] - x, low[1], low[2] - z],
        [high[0] - x, high[1], high[2] - z],
    )
}

/// Its four sides in a row, and a rule.
fn sides(stand: &Stand<'_>, place: [u32; 2]) -> Panel {
    let cut = cut(place);
    let [x, tall, z] = stand.size();
    let most = stand.most();
    let mut row = Row::default();
    let mut copies = Vec::new();
    // Where nothing says which side is its front, they are named as the file has them.
    let names = if stand.model.faces.from == "nothing" {
        ["-z side", "+x side", "+z side", "-x side"]
    } else {
        ["front", "its right side", "back", "its left side"]
    };
    // Turned a quarter to its left it looks to the right of the picture, and shows its right side.
    for (title, (more, wide)) in
        names
            .into_iter()
            .zip([(0.0, x), (90.0, z), (180.0, x), (-90.0, z)])
    {
        let at = row.room(wide.max(most * 0.2), most * 0.2, title);
        copies.push(stand.copy([-at, 0.0, 0.0], more));
    }
    // The rule is as high as the model, and at least as a quarter of its length.
    let (stripe, said) = stripe(most);
    let at = row.room(stripe, 0.0, &format!("{said} stripes"));
    let rule = Rule {
        at: [-at, 0.0, 0.0],
        stripe,
        stripes: (tall.max(most * 0.25) / stripe).ceil().max(1.0),
    };
    let low = [-row.end, stand.low[1].min(0.0), -z.max(x) / 2.0];
    let high = [
        0.0,
        stand.high[1].max(rule.stripe * rule.stripes),
        z.max(x) / 2.0,
    ];
    let camera = around(low, high, way(0.0, 4.0), LONG, cut);
    let own = Panel {
        copies,
        rules: vec![rule],
        ..panel("noon, from its four sides", camera, LONG, cut)
    };
    row.words_under(own)
}

/// The model by somebody 1.80 metres tall, in one scale.
fn beside(stand: &Stand<'_>, place: [u32; 2]) -> Panel {
    let cut = cut(place);
    let [x, _, z] = stand.size();
    let most = stand.most().max(PERSON);
    let mut row = Row::default();
    let at = row.room(z, most * 0.12, "it");
    let copy = stand.copy([-at, 0.0, 0.0], 90.0);
    let at = row.room(0.7, 0.0, "1.80 m");
    let deep = x.max(0.3) / 2.0;
    let camera = around(
        [-row.end, stand.low[1].min(0.0), -deep],
        [0.0, stand.high[1].max(PERSON), deep],
        way(0.0, 4.0),
        LONG,
        cut,
    );
    let own = Panel {
        copies: vec![copy],
        people: vec![[-at, 0.0, 0.0]],
        ..panel("beside somebody", camera, LONG, cut)
    };
    row.words_under(own)
}

/// Things side by side, from the left of a picture to its right.
#[derive(Default)]
struct Row {
    /// Where the last one ends.
    end: f32,
    next: f32,
    under: Vec<(f32, String)>,
}

impl Row {
    /// The middle of a place so wide, with room after it.
    fn room(&mut self, wide: f32, after: f32, title: &str) -> f32 {
        let at = self.next + wide / 2.0;
        self.end = self.next + wide;
        self.next = self.end + after;
        self.under.push((at, title.to_owned()));
        at
    }

    fn words_under(self, mut own: Panel) -> Panel {
        let under = self.under.into_iter();
        own.under = under
            .map(|(at, title)| (share(&own, [-at, 0.0, 0.0]), title))
            .collect();
        own
    }
}

/// How far over the width of a panel a point is, from 0 to 1.
fn share(panel: &Panel, point: Point) -> f32 {
    0.5 + projected(panel, point)[0] / panel.cut[0] as f32
}

/// The largest stripe that a rule of this height has at least four of.
fn stripe(tall: f32) -> (f32, &'static str) {
    let stripes = [(10.0, "10 m"), (1.0, "1 m"), (0.1, "10 cm"), (0.01, "1 cm")];
    let fits = stripes.into_iter().find(|(stripe, _)| tall / stripe >= 4.0);
    fits.unwrap_or((0.001, "1 mm"))
}

/// As near as a player comes: the head of what has one, or else the upper half.
fn close(stand: &Stand<'_>, place: [u32; 2]) -> Panel {
    let cut = cut(place);
    let (low, high) = centred(stand, 0.0);
    let size = stand.size();
    let head = stand.model.body.iter().any(|part| part.part == "head") && size[1] > size[0];
    let share = if head { 0.3 } else { 0.55 };
    // The part that is looked at: a share of its height from its top, and as much of its width.
    let wide = (size[1] * share).max(size[0].max(size[2]) * share) / 2.0;
    let half = |axis: usize| (size[axis] / 2.0).min(wide);
    let near = (
        [-half(0), high[1] - size[1] * share, low[2].max(-wide)],
        [half(0), high[1], high[2].min(wide)],
    );
    let camera = around(near.0, near.1, way(-30.0, 10.0), PLAYER, cut);
    Panel {
        copies: vec![stand.copy([0.0; 3], 0.0)],
        ..panel("close to, at noon", camera, PLAYER, cut)
    }
}

/// Plain clay, from the side where the first thing that was found is.
fn clay(stand: &Stand<'_>, place: [u32; 2]) -> Panel {
    let cut = cut(place);
    let centre = middle(stand.low, stand.high);
    let found = stand.model.findings.iter().find_map(|found| found.at);
    let from = found.map(|at| {
        let mut at = turned(at, stand.turn);
        at[1] += stand.lift;
        let off: Point = std::array::from_fn(|axis| at[axis] - centre[axis]);
        let level = off[0].hypot(off[2]);
        let round = if level > stand.most() * 0.02 {
            off[0].atan2(-off[2]).to_degrees()
        } else {
            145.0
        };
        // One looks into a hole at the top from above.
        let up = off[1].atan2(level).to_degrees().clamp(8.0, 50.0);
        (round, up)
    });
    let (round, up) = from.unwrap_or((145.0, 18.0));
    let camera = around(stand.low, stand.high, way(round, up), 30.0, cut);
    let title = if found.is_some() {
        "plain clay, what was found by number"
    } else {
        "plain clay, from behind"
    };
    Panel {
        clay: true,
        copies: vec![Copied {
            at: [0.0, stand.lift, 0.0],
            turn: stand.turn,
            clip: None,
            moment: 0.0,
        }],
        ..panel(title, camera, 30.0, cut)
    }
}

/// What a camera of the file sees.
fn seen(stand: &Stand<'_>, camera: &thrum_cook::BroughtCamera, place: [u32; 2]) -> Panel {
    let camera_at = (stand.standing(camera.at), stand.standing(camera.target));
    let title = format!("what the camera {:?} sees, at noon", one_line(&camera.name));
    Panel {
        copies: vec![stand.copy([0.0; 3], 0.0)],
        ..panel(title, camera_at, camera.fov, cut(place))
    }
}

/// What a body and a ray meet of it. A level has its marks, lamps and cameras there too.
fn solid(stand: &Stand<'_>, moves: bool, place: [u32; 2]) -> Panel {
    let cut = cut(place);
    let (low, high) = centred(stand, 0.0);
    let level = stand.model.level.is_some();
    // One looks down on a place, and at a thing.
    let from = if level {
        way(35.0, 38.0)
    } else {
        way(35.0, 14.0)
    };
    let title = if level {
        "what is solid, a box where the file asks for one; marks green, lamps yellow, cameras violet"
    } else if moves {
        "what a body that moves is made of, each hull in a colour"
    } else {
        "what is solid of one that stands"
    };
    Panel {
        solid: Some((stand.copy([0.0; 3], 0.0), moves)),
        ..panel(title, around(low, high, from, 30.0, cut), 30.0, cut)
    }
}

/// So far off that it is `pixels` high on a player's screen, at that size.
fn away(stand: &Stand<'_>, pixels: f32, place: [u32; 2]) -> Panel {
    let most = stand.most();
    let slope = (PLAYER.to_radians() / 2.0).tan() * 2.0 / DRAWN[1] as f32;
    let far = most / (pixels * slope);
    let target = middle(centred(stand, 0.0).0, centred(stand, 0.0).1);
    let from = way(35.0, 4.0);
    let mut eye: Point = std::array::from_fn(|axis| target[axis] + from[axis] * far);
    // A player's eyes are over the ground.
    eye[1] = eye[1].max(1.6_f32.min(far * 0.2));
    let far = if far >= 1.0 {
        format!("{far:.0} m")
    } else {
        format!("{:.0} cm", far * 100.0)
    };
    Panel {
        copies: vec![stand.copy([0.0; 3], 0.0)],
        ..panel(
            format!("{far} off, true size"),
            (eye, target),
            PLAYER,
            place,
        )
    }
}

/// One clip as a row of its poses.
fn poses(stand: &Stand<'_>, index: usize, place: [u32; 2]) -> Panel {
    let cut = cut(place);
    let clip = &stand.model.clips[index];
    // From its side one sees a step, and still a little of its front.
    let more = 60.0;
    let turn = stand.turn + more;
    let (low, high) = turned_box(clip.low, clip.high, turn);
    let lift = if stand.walks { stand.lift } else { -low[1] };
    let wide = (high[0] - low[0]).max((high[1] - low[1]) * 0.3) * 1.06;
    let mut copies = Vec::new();
    let mut under = Vec::new();
    for pose in 0..POSES {
        // The end of a loop is its start again.
        let steps = if clip.loops { POSES } else { POSES - 1 };
        // A clip that is played past its end begins again.
        let last = (clip.seconds - 0.001).max(0.0);
        let moment = (clip.seconds * pose as f32 / steps as f32).min(last);
        let middle = -(pose as f32 + 0.5) * wide;
        copies.push(Copied {
            at: [
                middle - f32::midpoint(low[0], high[0]),
                lift,
                -f32::midpoint(low[2], high[2]),
            ],
            turn,
            clip: Some(index),
            moment,
        });
        under.push((middle, format!("{moment:.2} s")));
    }
    let deep = (high[2] - low[2]) / 2.0;
    let ground = (low[1] + lift).min(0.0);
    let camera = around(
        [-wide * POSES as f32, ground, -deep],
        [0.0, high[1] + lift, deep],
        way(0.0, 5.0),
        LONG,
        cut,
    );
    let mut own = Panel {
        copies,
        ..panel(said(clip), camera, LONG, cut)
    };
    own.under = under
        .into_iter()
        .map(|(at, title)| (share(&own, [at, 0.0, 0.0]), title))
        .collect();
    own
}

fn said(clip: &Plays) -> String {
    let speed = clip.speed.map(|speed| format!(", {speed:.1} m/s"));
    let ends = if clip.loops {
        "loops"
    } else {
        "ends elsewhere"
    };
    let used = if clip.used_as == "own clip" {
        String::new()
    } else {
        format!(", {}", clip.used_as)
    };
    format!(
        "{}: {:.2} s, {ends}{used}{}",
        one_line(&clip.name),
        clip.seconds,
        speed.unwrap_or_default()
    )
}

/// What the viewer reads, a line for each thing.
fn subject(name: &str, stand: &Stand<'_>, panels: &[Panel]) -> Result<String, fmt::Error> {
    let mut text = window(name, stand)?;
    writeln!(text, "ticks {TICKS}")?;
    for panel in panels {
        let Light(height, bearing, moon, lamp) = panel.light;
        writeln!(
            text,
            "panel {} {} {} {height} {bearing} {moon} {}",
            spaced(panel.eye),
            spaced(panel.target),
            panel.fov,
            u8::from(panel.clay)
        )?;
        for copy in &panel.copies {
            let clip = copy
                .clip
                .map_or(-1, |clip| i64::try_from(clip).unwrap_or(-1));
            writeln!(
                text,
                "copy {} {} {clip} {}",
                spaced(copy.at),
                copy.turn,
                copy.moment
            )?;
        }
        if let Some((copy, moves)) = panel.solid {
            writeln!(
                text,
                "solid {} {} {}",
                spaced(copy.at),
                copy.turn,
                u8::from(moves)
            )?;
        }
        for at in &panel.people {
            writeln!(text, "person {}", spaced(*at))?;
        }
        for rule in &panel.rules {
            writeln!(
                text,
                "rule {} {} {}",
                spaced(rule.at),
                rule.stripe,
                rule.stripes
            )?;
        }
        if lamp {
            let size = stand.most();
            let at = [size * 0.9, stand.high[1] + size * 0.8, -size * 1.2];
            // As bright on it as a household bulb at two metres is on somebody.
            let lumens = (1000.0 * size * size).max(0.5);
            writeln!(text, "lamp {} {} {lumens}", spaced(at), size * 9.0)?;
        }
    }
    Ok(text)
}

/// What the viewer's window reads: the model and its clips alone.
fn window(name: &str, stand: &Stand<'_>) -> Result<String, fmt::Error> {
    let mut text = String::new();
    writeln!(text, "model {name}")?;
    writeln!(
        text,
        "box {} {}",
        spaced(stand.model.low),
        spaced(stand.model.high)
    )?;
    // A window looks at the middle of the model, wherever its file puts that.
    writeln!(
        text,
        "stand {} {}",
        stand.turn,
        spaced(stand.copy([0.0; 3], 0.0).at)
    )?;
    for clip in &stand.model.clips {
        writeln!(text, "clip {} {}", clip.seconds, written(&clip.name))?;
    }
    Ok(text)
}

/// What the viewer's window is told: the model, its clips and what was found in it.
pub(super) fn stage(name: &str, model: &Appraisal) -> Result<String, fmt::Error> {
    let mut text = window(name, &Stand::new(model))?;
    for finding in &model.findings {
        writeln!(text, "note {}", one_line(&finding.what))?;
    }
    Ok(text)
}

/// The name of a clip as the viewer reads it back whole, on one line.
fn written(name: &str) -> String {
    let name = name.replace('\\', "\\\\");
    name.replace('\n', "\\n").replace('\r', "\\r")
}

/// A name from a file without the characters that would end its line.
pub(super) fn one_line(name: &str) -> String {
    name.replace(char::is_control, " ")
}

fn spaced([x, y, z]: Point) -> String {
    format!("{x} {y} {z}")
}
