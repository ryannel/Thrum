//! Somebody's words and the names in the book, spelled alike so that they can be compared.

/// Somebody's words, as they are compared: each in one spelling, without the common ones.
#[derive(Debug, Clone)]
pub(crate) struct Search {
    /// The words as they were written, each beside its spelling in `said`.
    written: Vec<String>,
    pub(super) said: Vec<String>,
    /// The parts of names written as other engines write them.
    pub(super) apart: Vec<String>,
    /// The roots of `said` and of `apart`.
    names: [Vec<String>; 2],
    /// Every root, and those of two words beside each other written as one: `split screen` is
    /// `splitscreen` too.
    roots: Vec<String>,
}

impl PartialEq for Search {
    fn eq(&self, other: &Self) -> bool {
        self.names[0] == other.names[0]
    }
}

impl Search {
    pub(crate) fn new(words: &str) -> Self {
        let words = &lettered(words);
        let (written, said): (Vec<_>, Vec<_>) = spelled(words).unzip();
        let apart: Vec<_> = spelled(&parted(words)).map(|(_, word)| word).collect();
        let names = [&said, &apart].map(|words| words.iter().map(|word| root(word)).collect());
        let mut roots: Vec<String> = names.concat();
        roots.extend(joined(&said).chain(joined(&apart)));
        Self {
            written,
            said,
            apart,
            names,
            roots,
        }
    }

    /// How many words it is, with `HingeJoint2D` as three.
    pub(crate) fn len(&self) -> usize {
        self.said.len().max(self.apart.len())
    }

    /// Whether every word of a name was said, and in how many words. A name that is one word may
    /// have been said in two, as `nav mesh`.
    pub(crate) fn holds(&self, name: &Self) -> Option<usize> {
        let held = name.names.iter().any(|words| {
            let as_one = words.len() == 2 && self.has(&name.roots[name.roots.len() - 1]);
            as_one || !words.is_empty() && words.iter().all(|word| self.has(word))
        });
        let singly = |root| self.names.iter().any(|words| words.contains(root));
        let in_two = name.len() == 1 && !name.names[0].iter().all(singly);
        held.then(|| name.len() + usize::from(in_two))
    }

    /// Whether it is this name as code writes it, and nothing more.
    pub(crate) fn is(&self, name: &Self) -> bool {
        self.written == name.written
    }

    /// How many words of a name were said.
    pub(crate) fn shared(&self, name: &Self) -> usize {
        let said = name.names[1].iter().filter(|word| self.has(word));
        said.count()
    }

    fn has(&self, root: &String) -> bool {
        self.roots.contains(root)
    }

    /// The words that tell something and that none of these names have.
    pub(crate) fn left_by(&self, names: &[&Self]) -> Vec<&str> {
        let known = |root: &String| names.iter().any(|name| name.has(root));
        // Two words that a name writes as one are both known.
        let pairs: Vec<_> = joined(&self.said).map(|pair| known(&pair)).collect();
        let left = self.written.iter().enumerate().filter(|(index, word)| {
            let pair = pairs.get(*index) == Some(&true)
                || index
                    .checked_sub(1)
                    .is_some_and(|before| pairs.get(before) == Some(&true));
            let parts = Self::new(word);
            let whole = parts.names.iter().any(|words| words.iter().all(known));
            !(EMPTY.contains(&word.to_lowercase().as_str()) || pair || whole)
        });
        left.map(|(_, word)| word.as_str()).collect()
    }

    /// How many of the words tell something.
    pub(crate) fn telling(&self) -> usize {
        self.left_by(&[]).len()
    }

    /// How many of the words a text has, and how well: a title counts for more than a body.
    pub(crate) fn rank(&self, title: &str, body: &str) -> (usize, usize) {
        let said = rank(&self.said, title, body);
        said.max(rank(&self.names[0], title, body))
    }
}

/// The roots of each two neighbours written as one word.
fn joined(words: &[String]) -> impl Iterator<Item = String> {
    words
        .windows(2)
        .map(|pair| root(&format!("{}{}", pair[0], pair[1])))
}

/// Names of one letter and a sign, as words.
pub(crate) fn lettered(words: &str) -> String {
    let words = words.replace("C#", "CSharp").replace("c#", "CSharp");
    words.replace("C++", "Cpp").replace("c++", "Cpp")
}

/// What the forms of a word share: jumping and jump, moving and move, colour and color.
fn root(word: &str) -> String {
    // The level editor is no tile, and streaming no stream.
    if ["tiled", "streaming"].contains(&word) {
        return word.to_owned();
    }
    let mut root = word.replace("isation", "ization");
    let spellings = [
        ("ise", "ize"),
        ("ised", "ized"),
        ("ising", "izing"),
        ("our", "or"),
        ("tre", "ter"),
    ];
    for (british, american) in spellings {
        if let Some(stem) = root.strip_suffix(british).filter(|stem| stem.len() > 2) {
            root = format!("{stem}{american}");
        }
    }
    let vowel = |letter: char| "aeiouy".contains(letter);
    let stem = ["ing", "ed"].iter().find_map(|ending| {
        let stem = root.strip_suffix(ending)?;
        (stem.len() > 2 && stem.contains(vowel) && !stem.ends_with('e')).then_some(stem)
    });
    let Some(stem) = stem else {
        return root;
    };
    let [.., first, middle, last] = *stem.as_bytes() else {
        return root;
    };
    let (first, middle, last) = (char::from(first), char::from(middle), char::from(last));
    if middle == last {
        // Running is from run, and rolling from roll.
        let twice = !"lsz".contains(last) && !vowel(last);
        return stem[..stem.len() - usize::from(twice)].to_owned();
    }
    // Moving is from move and animated from animate, while loading and opening add nothing.
    let short = stem.matches(vowel).count() == 1 && !vowel(first) && vowel(middle);
    let long = ["at", "iz"].iter().any(|end| stem.ends_with(end)) && !vowel(first);
    let ends = !vowel(last) && !"wx".contains(last);
    if ends && (short || long) {
        format!("{stem}e")
    } else {
        stem.to_owned()
    }
}

/// The parts of names written as other engines write them: `RigidBody3D` is a rigid body in 3D.
fn parted(words: &str) -> String {
    let mut apart = String::new();
    for word in words.split(|character: char| !character.is_alphanumeric()) {
        let (flat, size) = ["2D", "3D", "2d", "3d"]
            .iter()
            .find_map(|size| Some((word.strip_suffix(size)?, *size)))
            .unwrap_or((word, ""));
        let mut before = ' ';
        for character in flat.chars() {
            // An iPhone is one word.
            let starts = flat.starts_with(before) && flat.find(character) == Some(1);
            if character.is_uppercase() && before.is_lowercase() && !starts {
                apart.push(' ');
            }
            apart.push(character);
            before = character;
        }
        apart.push(' ');
        apart.push_str(size);
        apart.push(' ');
    }
    apart
}

/// The words that say something, as written and in one spelling for a noun and its plural.
fn spelled(words: &str) -> impl Iterator<Item = (String, String)> {
    words
        .split(|character: char| !character.is_alphanumeric() && character != '_')
        .filter(|word| word.len() > 1 && !COMMON.contains(&word.to_lowercase().as_str()))
        .map(|written| {
            let word = written.to_lowercase();
            if let Some(stem) = word.strip_suffix("ies").filter(|stem| stem.len() > 2) {
                return (written.to_owned(), format!("{stem}y"));
            }
            let one = word
                .strip_suffix("es")
                .filter(|stem| stem.ends_with("sh") || stem.ends_with("ch") || stem.ends_with('x'))
                .or_else(|| word.strip_suffix('s'))
                .filter(|stem| stem.len() > 2 && !stem.ends_with('s'))
                .map_or(word.clone(), str::to_owned);
            (written.to_owned(), one)
        })
}

const COMMON: &[&str] = &[
    "a", "an", "and", "are", "be", "can", "did", "do", "does", "for", "from", "how", "i", "in",
    "is", "it", "my", "not", "of", "on", "or", "so", "that", "the", "this", "to", "what", "when",
    "where", "which", "why", "with",
];

/// Words that a question may have without asking for more.
const EMPTY: &[&str] = &[
    "add",
    "allow",
    "also",
    "another",
    "any",
    "at",
    "best",
    "between",
    "bring",
    "build",
    "built",
    "by",
    "change",
    "convert",
    "could",
    "create",
    "different",
    "easily",
    "easy",
    "else",
    "engine",
    "feature",
    "file",
    "files",
    "game",
    "games",
    "get",
    "give",
    "go",
    "good",
    "has",
    "have",
    "here",
    "into",
    "its",
    "just",
    "let",
    "like",
    "lot",
    "made",
    "make",
    "making",
    "many",
    "me",
    "more",
    "most",
    "multiple",
    "need",
    "nice",
    "one",
    "other",
    "own",
    "player",
    "players",
    "possible",
    "put",
    "really",
    "see",
    "set",
    "several",
    "should",
    "show",
    "shown",
    "simple",
    "some",
    "something",
    "support",
    "supported",
    "system",
    "than",
    "their",
    "them",
    "there",
    "thing",
    "things",
    "through",
    "thrum",
    "two",
    "use",
    "using",
    "via",
    "want",
    "way",
    "we",
    "will",
    "work",
    "would",
    "you",
    "your",
];

/// How many of the words a text has, and how well: a title counts for more than a body.
pub(super) fn rank(words: &[String], title: &str, body: &str) -> (usize, usize) {
    let (title, body) = (title.to_lowercase(), body.to_lowercase());
    let (mut matched, mut score) = (0, 0);
    for word in words {
        let whole = title
            .split(|character: char| !character.is_alphanumeric())
            .any(|part| part == word || part.strip_suffix('s') == Some(word));
        let points = if whole {
            40
        } else if title.contains(word.as_str()) {
            15
        } else {
            body.matches(word.as_str()).count().min(6)
        };
        matched += usize::from(points > 0);
        score += points;
    }
    // Among equal matches, the shorter title is the closer one.
    (matched, score * 100 / (100 + title.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_known_in_its_other_forms() {
        for (asked, name) in [
            ("jumping", "jump"),
            ("tween", "tweening"),
            ("splitscreen", "split screen"),
            ("nav mesh", "navmesh"),
            ("Path3D", "path 3D"),
            ("colour blind mode", "color blind"),
            ("localised text", "localize"),
            ("running", "run"),
            ("moving", "move"),
            ("animated", "animate"),
            ("loading", "load"),
            ("opening", "open"),
        ] {
            let held = Search::new(asked).holds(&Search::new(name));
            assert!(held.is_some(), "{asked}");
        }
        for (asked, name) in [
            ("string", "str"),
            ("speed", "spe"),
            ("screen", "split screen"),
            ("multiple cameras", "multiplayer"),
            ("colour blind mode", "modding"),
        ] {
            let held = Search::new(asked).holds(&Search::new(name));
            assert!(held.is_none(), "{asked}");
        }
    }

    #[test]
    fn what_no_name_has_is_left_as_it_was_written() {
        let asked = Search::new("Moving nav mesh for the players in RigidBody3D");
        let names = [Search::new("navmesh"), Search::new("rigid body 3D")];
        let names: Vec<_> = names.iter().collect();
        assert_eq!(asked.left_by(&names), ["Moving"]);
        assert_eq!(asked.telling(), 4);
    }
}
