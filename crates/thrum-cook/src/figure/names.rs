//! What a model's clips are for, by their names or by what its [`FigureFile`] says.

use super::file::FigureFile;

/// What a clip is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Use {
    Idle,
    /// A way of going, by its place in [`GAITS`] or in the file's list.
    Gait(usize),
    /// The same, backwards.
    Back(usize),
    TurnLeft,
    TurnRight,
    /// Leaving the ground.
    Jump,
    /// Coming down.
    Fall,
    Land,
    Climb,
}

impl Use {
    /// The word for it that a table shows.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Gait(_) => "gait",
            Self::Back(_) => "back",
            Self::TurnLeft => "turn left",
            Self::TurnRight => "turn right",
            Self::Jump => "jump",
            Self::Fall => "fall",
            Self::Land => "land",
            Self::Climb => "climb",
        }
    }
}

/// The words that name a gait, each with the forms that count as it.
const GAITS: [&[&str]; 7] = [
    &["walk", "walking"],
    &["jog", "jogging"],
    &["run", "running"],
    &["sprint", "sprinting"],
    &["trot", "trotting"],
    &["canter", "cantering"],
    &["gallop", "galloping"],
];

/// The clips that name another use, each with its words, `loop` among them. Of several, the one that
/// comes first here is taken.
const OTHERS: [(&[&str], Use); 15] = [
    (&["turn", "left"], Use::TurnLeft),
    (&["turn", "l"], Use::TurnLeft),
    (&["turn", "right"], Use::TurnRight),
    (&["turn", "r"], Use::TurnRight),
    (&["jump", "start"], Use::Jump),
    (&["fall"], Use::Fall),
    (&["falling"], Use::Fall),
    (&["jump", "loop"], Use::Fall),
    (&["jump", "idle"], Use::Fall),
    (&["land"], Use::Land),
    (&["landing"], Use::Land),
    (&["jump", "land"], Use::Land),
    (&["jump", "end"], Use::Land),
    (&["climb"], Use::Climb),
    (&["climbing"], Use::Climb),
];

/// A clip's name without the exporter's prefix.
pub(crate) fn own(name: &str) -> &str {
    name.rsplit('|').next().unwrap_or(name)
}

/// The words of a clip's name in small letters, without the exporter's prefix.
fn all_words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut before = ' ';
    for letter in own(name).chars() {
        if !letter.is_alphanumeric() || (letter.is_uppercase() && before.is_lowercase()) {
            words.push(String::new());
        }
        if letter.is_alphanumeric()
            && let Some(word) = words.last_mut()
        {
            word.extend(letter.to_lowercase());
        }
        before = letter;
    }
    words.retain(|word| !word.is_empty());
    words
}

/// The words of a clip's name in small letters, without the exporter's prefix or `loop`.
pub(crate) fn words(name: &str) -> Vec<String> {
    let mut words = all_words(name);
    words.retain(|word| word != "loop");
    words
}

/// What a clip called `name` is for, and which of several such clips it is: a plain name comes
/// before one that ends in a letter, and those go by letter. Any other word makes it a clip of
/// its own.
pub(super) fn used_for(name: &str) -> Option<(Use, String)> {
    let whole = all_words(name);
    for (place, (named, kind)) in OTHERS.iter().enumerate() {
        let mut words = whole.iter().map(String::as_str);
        if !named.iter().all(|word| words.next() == Some(word)) {
            continue;
        }
        let mut rest = &whole[named.len()..];
        if let [word, more @ ..] = rest
            && word == "loop"
        {
            rest = more;
        }
        let which = match rest {
            [] => "",
            [letter] if letter.len() == 1 => letter,
            _ => continue,
        };
        return Some((*kind, format!("{place:02}{which}")));
    }
    let words = words(name);
    let (first, rest) = words.split_first()?;
    let (kind, rest) = if first == "idle" {
        (Use::Idle, rest)
    } else {
        let gait = GAITS.iter().position(|names| names.contains(&&**first))?;
        match rest {
            [way, rest @ ..] if matches!(&**way, "fwd" | "forward" | "forwards") => {
                (Use::Gait(gait), rest)
            }
            [way, rest @ ..] if matches!(&**way, "back" | "backward" | "backwards" | "bwd") => {
                (Use::Back(gait), rest)
            }
            rest => (Use::Gait(gait), rest),
        }
    };
    match rest {
        [] => Some((kind, String::new())),
        [letter] if letter.len() == 1 => Some((kind, letter.clone())),
        _ => None,
    }
}

/// A clip that a figure's file names and nobody has.
pub(crate) struct NotThere(pub(crate) String);

/// What the clips of these names are for, as places in the list: what `file` says, and by name what
/// it leaves out. `None` without an idle and at least one gait.
pub(crate) fn chosen(
    names: &[&str],
    file: Option<&FigureFile>,
) -> Result<Option<Vec<(usize, Use)>>, NotThere> {
    let found = uses(names, file)?;
    let has = |wanted: fn(&Use) -> bool| found.iter().any(|(_, kind)| wanted(kind));
    let walks = has(|kind| *kind == Use::Idle) && has(|kind| matches!(kind, Use::Gait(_)));
    Ok(walks.then_some(found))
}

/// The uses of these clips, whether or not they make a figure, in the order of [`Use`].
pub(crate) fn uses(
    names: &[&str],
    file: Option<&FigureFile>,
) -> Result<Vec<(usize, Use)>, NotThere> {
    let place = |wanted: &str| {
        let same = |name: &&str| *name == wanted;
        let alike = |name: &&str| own(name) == wanted;
        let found = names.iter().position(same);
        let found = found.or_else(|| names.iter().position(alike));
        found.ok_or_else(|| NotThere(wanted.to_owned()))
    };
    let mut said = Vec::new();
    if let Some(file) = file {
        let turns = file.turns.as_ref();
        let one = [
            (file.idle.as_ref(), Use::Idle),
            (file.back.as_ref(), Use::Back(0)),
            (turns.map(|(left, _)| left), Use::TurnLeft),
            (turns.map(|(_, right)| right), Use::TurnRight),
            (file.jump.as_ref(), Use::Jump),
            (file.fall.as_ref(), Use::Fall),
            (file.land.as_ref(), Use::Land),
            (file.climb.as_ref(), Use::Climb),
        ];
        for (name, kind) in one {
            if let Some(name) = name {
                said.push((place(name)?, kind));
            }
        }
        for (index, name) in file.gaits.iter().enumerate() {
            said.push((place(name)?, Use::Gait(index)));
        }
    }
    let family = |kind: &Use| std::mem::discriminant(kind);
    let open = |kind: &Use| said.iter().all(|(_, known)| family(known) != family(kind));
    let mut named: Vec<(Use, String, usize)> = names
        .iter()
        .enumerate()
        .filter(|(index, _)| said.iter().all(|(known, _)| known != index))
        .filter_map(|(index, name)| used_for(name).map(|(kind, which)| (kind, which, index)))
        .filter(|(kind, ..)| open(kind))
        .collect();
    named.sort();
    named.dedup_by_key(|(kind, ..)| *kind);
    let mut found: Vec<(usize, Use)> = said.clone();
    found.extend(named.into_iter().map(|(kind, _, index)| (index, kind)));
    found.sort_by_key(|(_, kind)| *kind);
    Ok(found)
}

/// What a model with these uses lacks to walk as a figure, or `None` for one that has it.
pub(crate) fn lacks(names: &[&str], file: Option<&FigureFile>) -> Option<&'static str> {
    let found = uses(names, file).unwrap_or_default();
    let has = |wanted: fn(&Use) -> bool| found.iter().any(|(_, kind)| wanted(kind));
    let idle = has(|kind| *kind == Use::Idle);
    let gait = has(|kind| matches!(kind, Use::Gait(_)));
    match (idle, gait) {
        (true, true) => None,
        (true, false) => Some("it has no clip of a gait, such as Walk or Run"),
        (false, true) => Some("it has no clip called Idle"),
        (false, false) if !names.is_empty() => {
            Some("it has no clip called Idle and none of a gait, such as Walk")
        }
        (false, false) => Some("it has no clips"),
    }
}
