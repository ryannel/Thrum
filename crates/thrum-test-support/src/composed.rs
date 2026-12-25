//! Choose, of many shaders composed from the same pieces, the few that hold everything the others do.
//!
//! The renderer composes a forward shader for every combination of its features: thousands of texts that
//! differ in a handful of functions. The compiler's word on a function rests on the function's text and on
//! what the names in it stand for. [`covering`] therefore keeps a shader only when some part of it has not
//! been seen with the same surroundings before, and compiling those proves what compiling all of them does.

use std::collections::{HashMap, HashSet};

/// What a function does to whoever calls it that its first line does not say: a caller in the wrong stage, or
/// under a branch, is refused for it.
const EFFECTS: [&[&str]; 5] = [
    &[
        "dpdx",
        "dpdxCoarse",
        "dpdxFine",
        "dpdy",
        "dpdyCoarse",
        "dpdyFine",
        "fwidth",
        "fwidthCoarse",
        "fwidthFine",
        "textureSample",
        "textureSampleBias",
        "textureSampleCompare",
    ],
    &["discard"],
    &[
        "workgroupBarrier",
        "storageBarrier",
        "textureBarrier",
        "workgroupUniformLoad",
    ],
    &["textureStore", "textureAtomicMin", "textureAtomicMax"],
    &["ray_query", "rayQueryInitialize", "rayQueryProceed"],
];

/// One thing declared at the top level.
struct Declared {
    name: u32,
    /// What those who name it can tell of it: a function's first line, or the whole of anything else.
    outside: u64,
    outside_names: Vec<u32>,
    /// The names in a function's body, which bring their effects.
    inside_names: Vec<u32>,
    effects: u64,
    /// Its `@group` and `@binding`.
    binding: Option<u64>,
}

/// The text from one line that starts with `}` to the next, analysed once however many shaders hold it.
struct Piece {
    names: Vec<u32>,
    declared: Vec<Declared>,
    /// `enable` and its like, which hold for the whole shader.
    directives: u64,
    /// The file that the text after this piece comes from, if the piece says.
    file: Option<u64>,
    /// Whether it ends outside every bracket, as it began.
    closes: bool,
}

fn mix(hash: u64, value: u64) -> u64 {
    (hash ^ value)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .rotate_left(29)
}

fn hashed(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

/// A piece's words and marks, without its comments.
fn tokens(text: &str) -> impl Iterator<Item = &str> {
    let bytes = text.as_bytes();
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let first = *bytes.get(at)?;
            let word = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
            if first.is_ascii_whitespace() {
                at += 1;
            } else if text[at..].starts_with("//") {
                at += text[at..].find('\n').unwrap_or(text.len() - at);
            } else if text[at..].starts_with("/*") {
                at += text[at..].find("*/").map_or(text.len() - at, |end| end + 2);
            } else {
                let length = bytes[at..]
                    .iter()
                    .take_while(|byte| word(byte))
                    .count()
                    .max(1);
                let length = if first.is_ascii() {
                    length
                } else {
                    text[at..].chars().next()?.len_utf8()
                };
                at += length;
                return Some(&text[at - length..at]);
            }
        }
    })
}

#[derive(Default)]
struct Names<'a>(HashMap<&'a str, u32>);

impl<'a> Names<'a> {
    fn id(&mut self, name: &'a str) -> u32 {
        let next = u32::try_from(self.0.len()).expect("names of a shader");
        *self.0.entry(name).or_insert(next)
    }

    fn all(&mut self, tokens: &[&'a str]) -> Vec<u32> {
        let words = tokens.iter().filter(|token| {
            token.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
        });
        let mut ids: Vec<u32> = words.map(|word| self.id(word)).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

/// The attributes an item begins with, and the rest of it.
fn attributes<'s, 'a>(item: &'s [&'a str]) -> (&'s [&'a str], &'s [&'a str]) {
    let mut at = 0;
    while item.get(at) == Some(&"@") {
        at += 2;
        if item.get(at) == Some(&"(") {
            at += item[at..]
                .iter()
                .position(|token| *token == ")")
                .map_or(1, |end| end + 1);
        }
    }
    item.split_at(at.min(item.len()))
}

fn declared<'a>(item: &[&'a str], names: &mut Names<'a>) -> Option<Declared> {
    let (attributes, rest) = attributes(item);
    let (&keyword, after) = rest.split_first()?;
    let name = match keyword {
        "var" if after.first() == Some(&"<") => {
            after.iter().skip_while(|token| **token != ">").nth(1)?
        }
        "fn" | "struct" | "const" | "override" | "alias" | "var" => after.first()?,
        _ => return None,
    };
    let body = (keyword == "fn").then(|| item.iter().position(|token| *token == "{"));
    let (outside, inside) = item.split_at(body.flatten().unwrap_or(item.len()));
    let effects = EFFECTS.iter().enumerate();
    let effects = effects.filter(|(_, words)| inside.iter().any(|token| words.contains(token)));
    let binding = attributes.contains(&"binding");
    Some(Declared {
        name: names.id(name),
        outside: outside
            .iter()
            .fold(0, |hash, token| mix(hash, hashed(token))),
        outside_names: names.all(outside),
        inside_names: names.all(inside),
        effects: effects.map(|(bit, _)| 1 << bit).sum(),
        binding: binding.then(|| {
            attributes
                .iter()
                .fold(0, |hash, token| mix(hash, hashed(token)))
        }),
    })
}

fn piece<'a>(text: &'a str, names: &mut Names<'a>) -> Piece {
    let tokens: Vec<&str> = tokens(text).collect();
    let mut found = Piece {
        names: names.all(&tokens),
        declared: Vec::new(),
        directives: 0,
        file: text
            .lines()
            .rev()
            .find(|line| line.starts_with("// thrum-wgsl-"))
            .map(hashed),
        closes: true,
    };
    let (mut depth, mut start) = (0_i32, 0);
    for (at, &token) in tokens.iter().enumerate() {
        depth += match token {
            "{" | "(" | "[" => 1,
            "}" | ")" | "]" => -1,
            _ => 0,
        };
        if depth != 0 || !matches!(token, ";" | "}") {
            continue;
        }
        let item = &tokens[start..=at];
        start = at + 1;
        match declared(item, names) {
            Some(it) => found.declared.push(it),
            None if item.len() > 1 => {
                let text = item.iter().fold(0, |hash, token| mix(hash, hashed(token)));
                found.directives = mix(found.directives, text);
            }
            None => {}
        }
    }
    found.closes = depth == 0 && start == tokens.len();
    found
}

/// What the names of one shader stand for.
struct Surroundings<'p> {
    /// By name: where it is declared, and what those who name it can tell of it.
    declared: Vec<Option<&'p Declared>>,
    seen: Vec<Option<(u64, u64)>>,
}

impl Surroundings<'_> {
    /// What a name stands for, all the way down, and its effects. A name declared nowhere is nothing.
    fn of(&mut self, name: u32) -> (u64, u64) {
        let index = name as usize;
        if let Some(known) = self.seen[index] {
            return known;
        }
        let Some(it) = self.declared[index] else {
            return (0, 0);
        };
        // A name inside its own declaration, such as a parameter's.
        self.seen[index] = Some((1, 0));
        let mut stands = it.outside;
        for &other in &it.outside_names {
            stands = mix(stands, self.of(other).0);
        }
        let inside = it.inside_names.iter();
        let effects = inside.fold(it.effects, |effects, &other| effects | self.of(other).1);
        let whole = (mix(stands, effects), effects);
        self.seen[index] = Some(whole);
        whole
    }
}

/// The pieces of many composed shaders, each kept once: the text up to and with a line that starts with `}`.
#[derive(Default)]
pub struct Pieces<'a> {
    known: HashMap<&'a str, usize>,
    /// Each piece's text, by its place in what [`split`](Self::split) returns.
    pub texts: Vec<&'a str>,
}

impl<'a> Pieces<'a> {
    /// The pieces of one shader, in order.
    pub fn split(&mut self, source: &'a str) -> Vec<usize> {
        let bytes = source.as_bytes();
        let mut start = 0;
        let mut held = Vec::new();
        let lines = source.match_indices('\n').map(|(at, _)| at + 1);
        for line in lines.filter(|line| bytes.get(*line) == Some(&b'}')) {
            let end = line + source[line..].find('\n').unwrap_or(source.len() - line);
            held.push(&source[start..end]);
            start = end;
        }
        held.push(&source[start..]);
        let place = |text| {
            *self.known.entry(text).or_insert_with(|| {
                self.texts.push(text);
                self.texts.len() - 1
            })
        };
        held.into_iter().map(place).collect()
    }
}

/// The places in `sources` of those that between them hold every declaration in every surrounding it has
/// anywhere, in order. Compiling the others would tell nothing new.
///
/// # Panics
/// Fails when a shader has more names or pieces than a `u32` counts.
#[must_use]
pub fn covering(sources: &[&str]) -> Vec<usize> {
    let mut names = Names::default();
    let mut texts = Pieces::default();
    let held: Vec<Vec<usize>> = sources.iter().map(|source| texts.split(source)).collect();
    let pieces: Vec<Piece> = texts
        .texts
        .iter()
        .map(|text| piece(text, &mut names))
        .collect();
    let mut met = HashSet::new();
    let count = names.0.len();
    held.iter()
        .enumerate()
        .filter(|(_, held)| {
            let mut around = Surroundings {
                declared: vec![None; count],
                seen: vec![None; count],
            };
            let mut whole = 0;
            let mut bindings = HashSet::new();
            let mut fresh = false;
            for &at in *held {
                let piece = &pieces[at];
                // A piece cut in the middle of something, or a name twice, is a matter of the whole text.
                fresh |= !piece.closes;
                whole = mix(whole, piece.directives);
                for it in &piece.declared {
                    let place = &mut around.declared[it.name as usize];
                    fresh |= place.is_some();
                    *place = Some(it);
                    if let Some(binding) = it.binding
                        && !bindings.insert(binding)
                    {
                        whole = mix(whole, binding);
                    }
                }
            }
            let mut file = 0;
            for &at in *held {
                let piece = &pieces[at];
                let stands = piece
                    .names
                    .iter()
                    .fold(mix(whole, file), |hash, &name| mix(hash, around.of(name).0));
                fresh |= met.insert((at, stands));
                file = piece.file.unwrap_or(file);
            }
            fresh
        })
        .map(|(at, _)| at)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::covering;

    fn light(returns: &str, value: &str) -> String {
        format!("fn light(at: vec3<f32>) -> {returns} {{\n    return {value};\n}}\n")
    }
    const SHADE: &str = "fn shade(at: vec3<f32>) -> f32 {\n    return light(at) * strength;\n}\n";
    const EDGE: &str = "fn edge(at: vec3<f32>) -> f32 {\n    return at.y;\n}\n";

    #[test]
    fn a_shader_is_kept_only_for_a_part_that_has_new_surroundings() {
        let strong = "const strength = 1.0;\n";
        let usual = light("f32", "at.x");
        let plain = format!("{strong}{usual}{SHADE}");
        let edged = format!("{strong}{usual}{EDGE}");
        // It has nothing that the two before it do not have.
        let both = format!("{strong}{usual}{SHADE}{EDGE}");
        assert_eq!(covering(&[&plain, &plain, &edged, &both]), [0, 2]);
        // The same function in a shader where a name in it stands for something else.
        for other in [
            format!("const strength = 2u;\n{usual}{SHADE}"),
            format!("{usual}{SHADE}"),
            format!("{strong}{}{SHADE}", light("f16", "at.x")),
            format!("{strong}{}{SHADE}", light("f32", "dpdx(at.x)")),
            format!("enable f16;\n{plain}"),
            format!("{plain}{SHADE}"),
            format!("{plain}fn open() {{\n"),
        ] {
            assert_eq!(
                covering(&[&plain, &both, &other]).last(),
                Some(&2),
                "{other}"
            );
        }
        // What a function does inside is its own matter.
        let double = light("f32", "at.x * 2.0");
        let doubled = format!("{strong}{double}{SHADE}");
        let shaded = format!("{strong}{double}{SHADE}{EDGE}");
        assert_eq!(covering(&[&plain, &edged, &doubled, &shaded]), [0, 1, 2]);
    }

    #[test]
    fn a_type_two_names_away_and_a_place_taken_twice_are_surroundings() {
        let shader = |part: &str, more: &str| {
            format!(
                "struct Part {{\n    {part}\n}}\nstruct Whole {{\n    part: Part,\n}}\n\
                 @group(0) @binding(0) var<uniform> whole: Whole;\n{more}\
                 fn read() -> f32 {{\n    return whole.part.a;\n}}\n"
            )
        };
        let one = shader("a: f32,", "");
        let other = shader("a: u32,", "");
        assert_eq!(covering(&[&one, &other]), [0, 1]);
        let texture =
            |place| format!("@group(0) @binding({place}) var texture: texture_2d<f32>;\n");
        let (free, taken) = (
            shader("a: f32,", &texture(1)),
            shader("a: f32,", &texture(0)),
        );
        assert_eq!(covering(&[&one, &free, &taken]), [0, 1, 2]);
    }
}
