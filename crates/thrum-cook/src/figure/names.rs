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
    /// Standing or going in the stance of this place in [`stances`].
    In(u8, Posed),
}

/// What a clip of a stance is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Posed {
    Idle,
    Gait(usize),
    Back(usize),
}

impl Use {
    /// The set that it belongs to, 0 for the ones with no stance, and what it is there.
    pub(crate) const fn parted(self) -> (usize, Self) {
        match self {
            Self::In(stance, posed) => {
                let own = match posed {
                    Posed::Idle => Self::Idle,
                    Posed::Gait(gait) => Self::Gait(gait),
                    Posed::Back(gait) => Self::Back(gait),
                };
                (stance as usize + 1, own)
            }
            own => (0, own),
        }
    }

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
            Self::In(_, Posed::Idle) => "stance idle",
            Self::In(_, Posed::Gait(_)) => "stance gait",
            Self::In(_, Posed::Back(_)) => "stance back",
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

/// Words that a clip's name has beside its stance, and that make no stance of their own.
const PLAIN: [&str; 14] = [
    "left", "right", "l", "r", "start", "stop", "end", "to", "in", "out", "turn", "jump", "fall",
    "land",
];

/// The stance that a clip called `name` stands or goes in, as a game's catalog names it, and what
/// it is there: `Crouch_Idle`, `Crouch_Walk`, `Crouch_Fwd`, or `Idle_Torch` and `Walk_Torch`.
fn posed(name: &str) -> Option<(String, Posed, String)> {
    if used_for(name).is_some() {
        return None;
    }
    let mut words = words(name);
    let which = match words.last() {
        Some(last) if last.len() == 1 => words.pop()?,
        _ => String::new(),
    };
    let gait = |word: &str| GAITS.iter().position(|names| names.contains(&word));
    let ahead = |word: &str| matches!(word, "fwd" | "forward" | "forwards");
    let behind = |word: &str| matches!(word, "back" | "backward" | "backwards" | "bwd");
    let mut kind = None;
    let mut backs = false;
    let mut fore = false;
    words.retain(|word| {
        let word = &**word;
        if word == "idle" && kind.is_none() {
            kind = Some(Posed::Idle);
        } else if let Some(gait) = gait(word).filter(|_| kind.is_none()) {
            kind = Some(Posed::Gait(gait));
        } else if ahead(word) {
            fore = true;
        } else if behind(word) {
            backs = true;
        } else {
            return true;
        }
        false
    });
    let kind = match (kind, fore, backs) {
        // `Crouch_Fwd` has only the way it goes.
        (None, true, false) => Posed::Gait(0),
        (None, false, true) => Posed::Back(0),
        (Some(Posed::Gait(gait)), _, true) => Posed::Back(gait),
        (Some(kind), _, false) => kind,
        _ => return None,
    };
    let own = words.first()?;
    if words.iter().any(|word| PLAIN.contains(&&**word)) {
        return None;
    }
    let stance = match &**own {
        "crouch" | "crouched" | "crouching" if words.len() == 1 => "CROUCHED".to_owned(),
        _ => words.join("_").to_uppercase(),
    };
    Some((stance, kind, which))
}

/// The stances that clips of these names make: what `file` says, and by name each that has a way of
/// standing and one of going.
pub(crate) fn stances(names: &[&str], file: Option<&FigureFile>) -> Vec<String> {
    let mut found: Vec<String> = file
        .iter()
        .flat_map(|file| file.stances.keys().cloned())
        .collect();
    let said = found.len();
    let posed: Vec<_> = names.iter().filter_map(|name| posed(name)).collect();
    let has = |stance: &str, wanted: fn(&Posed) -> bool| {
        let same = |(own, kind, _): &&(String, Posed, String)| own == stance && wanted(kind);
        posed.iter().any(|known| same(&known))
    };
    let mut named: Vec<String> = posed.iter().map(|(stance, ..)| stance.clone()).collect();
    named.sort();
    named.dedup();
    named.retain(|stance| {
        has(stance, |kind| *kind == Posed::Idle)
            && has(stance, |kind| matches!(kind, Posed::Gait(_)))
            && !found[..said].contains(stance)
    });
    found.extend(named);
    found.truncate(usize::from(u8::MAX));
    found
}

/// The clips of each stance.
fn uses_of_stances(
    names: &[&str],
    file: Option<&FigureFile>,
    place: impl Fn(&str) -> Result<usize, NotThere>,
) -> Result<Vec<(usize, Use)>, NotThere> {
    let mut found = Vec::new();
    for (stance, own) in (0_u8..).zip(stances(names, file)) {
        if let Some(told) = file.and_then(|file| file.stances.get(&own)) {
            found.push((place(&told.idle)?, Use::In(stance, Posed::Idle)));
            for (index, gait) in told.gaits.iter().enumerate() {
                found.push((place(gait)?, Use::In(stance, Posed::Gait(index))));
            }
            if let Some(back) = &told.back {
                found.push((place(back)?, Use::In(stance, Posed::Back(0))));
            }
            continue;
        }
        let mut named: Vec<(Posed, String, usize)> = names
            .iter()
            .enumerate()
            .filter_map(|(index, name)| {
                let (of, kind, which) = posed(name)?;
                (of == own).then_some((kind, which, index))
            })
            .collect();
        named.sort();
        named.dedup_by_key(|(kind, ..)| *kind);
        found.extend(
            named
                .into_iter()
                .map(|(kind, _, index)| (index, Use::In(stance, kind))),
        );
    }
    Ok(found)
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
    // One clip has one use, and the plain ones come first.
    let posed = uses_of_stances(names, file, place)?;
    let free = |(index, _): &(usize, Use)| found.iter().all(|(known, _)| known != index);
    let posed: Vec<_> = posed.into_iter().filter(free).collect();
    found.extend(posed);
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
