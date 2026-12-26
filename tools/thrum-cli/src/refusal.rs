//! What the tool says when it does not do what it was asked: one message, one code and one shape,
//! whether a person, a script or an MCP client reads it.

use std::{borrow::Cow, error::Error, fmt, process::ExitCode};

use serde_json::{Map, Value, json};

/// How a command ended, which is its exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ending {
    /// The command did what it was asked.
    Done = 0,
    /// The game, one of its files or its build was refused.
    Refused = 1,
    /// The command line was not understood, so nothing ran.
    CommandLine = 2,
    /// The folder holds no game that this tool can use, or no game is running there.
    NoGame = 3,
    /// A program, SDK target or device that the command needs is not installed.
    MissingTool = 4,
}

impl Ending {
    pub(crate) const ALL: [Self; 5] = [
        Self::Done,
        Self::Refused,
        Self::CommandLine,
        Self::NoGame,
        Self::MissingTool,
    ];

    pub(crate) fn code(self) -> u8 {
        self as u8
    }

    /// How a command that was refused with `code` ends.
    fn of(code: &str) -> Self {
        match code {
            "invalid-command" | "unknown-name" => Self::CommandLine,
            "no-game" | "no-running-game" => Self::NoGame,
            "missing-tool" => Self::MissingTool,
            _ => Self::Refused,
        }
    }

    pub(crate) fn meaning(self) -> &'static str {
        match self {
            Self::Done => "The command did what it was asked.",
            Self::Refused => "The game, one of its files or its build was refused.",
            Self::CommandLine => "The command line was not understood, so nothing ran.",
            Self::NoGame => {
                "This folder holds no game that this tool can use, or no game is running here."
            }
            Self::MissingTool => {
                "A program, SDK target or device that the command needs is not installed."
            }
        }
    }
}

impl From<Ending> for ExitCode {
    fn from(ending: Ending) -> Self {
        Self::from(ending.code())
    }
}

/// The tool's own error codes and what each means. The SDK's are the book's T codes.
pub(crate) const CODES: [(&str, &str); 30] = [
    (
        "refused",
        "The message says what was refused. It fits no other code.",
    ),
    (
        "invalid-command",
        "The command line names an unknown command, flag or value.",
    ),
    (
        "invalid-arguments",
        "An MCP tool's arguments do not fit its schema. `field` names the argument.",
    ),
    (
        "unknown-tool",
        "There is no MCP tool by that name. `nearest` lists the closest.",
    ),
    (
        "invalid-request",
        "The game could not read a dev link request.",
    ),
    (
        "unknown-request",
        "The tools server passes on no request by that name.",
    ),
    (
        "unknown-name",
        "`docs`, `describe` or `catalog` has nothing by that name, or the model plays no such clip. `nearest` lists the closest, and `left_out` the clips that the file has and Thrum does not play.",
    ),
    (
        "no-game",
        "This folder holds no Thrum game, or its SDK does not match this tool.",
    ),
    (
        "no-running-game",
        "No game is running here. Start one with `thrum run` or the `start` tool.",
    ),
    (
        "already-running",
        "Stop the current game before starting another.",
    ),
    (
        "not-in-a-scene",
        "An engine scene has no entities, rules, players or past, so it cannot answer this. The message says what to use.",
    ),
    (
        "not-attached",
        "The game has not connected to its tools server, or has too many requests waiting.",
    ),
    (
        "no-answer",
        "The game did not answer in time, exited or closed its link.",
    ),
    (
        "missing-tool",
        "Install the program, target or device that the message names.",
    ),
    (
        "second-browser-binding",
        "A crate of the game brings its own copy of what ties a page to the browser. The message names it.",
    ),
    (
        "reload-unavailable",
        "Only a solo game that this server started can reload.",
    ),
    (
        "reload-refused",
        "The saved edit was refused, and the game keeps what it had.",
    ),
    (
        "experiment-refused",
        "The experiment stopped, and the game went back to where it began.",
    ),
    (
        "rewind-failed",
        "The game could not return to the marked tick. Check `status` before continuing.",
    ),
    (
        "changed-since",
        "Somebody changed, undid or kept that value since you listed it. List the changes again.",
    ),
    (
        "keep-again",
        "Writing the value would change more than it, or the source was edited meanwhile. The message says which. Keep it again to mean it.",
    ),
    (
        "cannot-keep",
        "No one number of the source gives that value. The message names the line that does, to edit yourself.",
    ),
    ("no-subscription", "No subscription of yours has that ID."),
    (
        "watch-unavailable",
        "The watcher's receipt expired, or this game has no watcher.",
    ),
    (
        "unsupported-format",
        "The cooker does not read that kind of file, or a pose was asked of one that is no model. The reply lists the kinds that fit.",
    ),
    (
        "missing-inputs",
        "The file names others that are not there. `missing_inputs` lists them.",
    ),
    (
        "invalid-source",
        "The file is damaged or incomplete. `reason` says how.",
    ),
    ("io-error", "A file could not be read or written."),
    (
        "tool-fault",
        "An MCP tool failed on a fault in thrum itself. The session and its game go on.",
    ),
    ("internal-error", "The tool could not write its own reply."),
];

/// A refusal with a code, an exit code and any details a reader can act on.
#[derive(Debug, Clone)]
pub(crate) struct Refusal {
    code: Cow<'static, str>,
    message: String,
    ending: Ending,
    details: Map<String, Value>,
}

impl Refusal {
    pub(crate) fn new(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self {
        let code = code.into();
        Self {
            ending: Ending::of(&code),
            code,
            message: message.into(),
            details: Map::new(),
        }
    }

    /// The refusal that another part told as a document.
    pub(crate) fn told(document: Value) -> Self {
        let mut document = shaped(document);
        let fields = document.as_object_mut().expect("an object");
        let mut text = |field| match fields.remove(field) {
            Some(Value::String(text)) => text,
            other => other.unwrap_or_default().to_string(),
        };
        let mut refusal = Self::new(text("error_code"), text("error"));
        fields.remove("success");
        refusal.details = std::mem::take(fields);
        refusal
    }

    /// The same refusal of a command line, which ran nothing.
    pub(crate) fn misread(mut self) -> Self {
        if self.code == "invalid-arguments" {
            self.code = "invalid-command".into();
        }
        self.ending = Ending::CommandLine;
        self
    }

    /// Whether this is the refusal with `code`.
    pub(crate) fn is(&self, code: &str) -> bool {
        self.code == code
    }

    pub(crate) fn with(mut self, field: &str, value: impl Into<Value>) -> Self {
        self.details.insert(field.to_owned(), value.into());
        self
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str(&self.message)
    }
}

impl Error for Refusal {}

/// How the command ends for `error`.
pub(crate) fn ending(error: &(dyn Error + 'static)) -> Ending {
    if let Some(refusal) = error.downcast_ref::<Refusal>() {
        return refusal.ending;
    }
    let told = document(error);
    Ending::of(told["error_code"].as_str().unwrap_or_default())
}

/// The one document a refused command or tool answers with: `success` false, `error` and
/// `error_code`, then what else is known.
pub(crate) fn document(error: &(dyn Error + 'static)) -> Value {
    document_as(error, "refused")
}

/// As `document`, with `code` for an error that carries none.
pub(crate) fn document_as(error: &(dyn Error + 'static), code: &str) -> Value {
    if let Some(refusal) = error.downcast_ref::<Refusal>() {
        let mut document = json!({
            "success": false, "error": refusal.message, "error_code": refusal.code,
        });
        let fields = document.as_object_mut().expect("an object");
        fields.extend(refusal.details.clone());
        return document;
    }
    from_text(&error.to_string(), code)
}

/// The document of a refusal that reached here as text, or as another part's JSON.
pub(crate) fn from_text(text: &str, code: &str) -> Value {
    let mut document = match serde_json::from_str(text) {
        Ok(Value::Object(fields)) => Value::Object(fields),
        _ => json!({"error": text}),
    };
    if document.get("error_code").is_none() {
        let known = ["error", "message"]
            .into_iter()
            .find_map(|field| book_code(document[field].as_str()?));
        let given = document["code"].as_str().or(known).unwrap_or(code);
        if document.get("findings").is_none() {
            document["error_code"] = given.to_owned().into();
        }
    }
    shaped(document)
}

/// Give a refusal that another part wrote the fields that every refusal has.
pub(crate) fn shaped(mut document: Value) -> Value {
    if document.get("error").is_none() {
        let first = match document["findings"]
            .as_array()
            .and_then(|rows| rows.first())
        {
            Some(finding) => finding.clone(),
            None => document.clone(),
        };
        let more = document["findings"].as_array().map_or(0, Vec::len);
        let mut message = first["message"].as_str().unwrap_or("refused").to_owned();
        if more > 1 {
            message = format!("{message} (and {} more in `findings`)", more - 1);
        }
        document["error"] = message.into();
        if let Some(code) = first["code"].as_str() {
            document["error_code"] = code.into();
        }
        if document.get("findings").is_none() {
            let fields = document.as_object_mut().expect("an object");
            fields.remove("message");
            fields.remove("code");
        }
    }
    if document.get("error_code").is_none() {
        let code = document["error"].as_str().and_then(book_code);
        document["error_code"] = code.unwrap_or("refused").into();
    }
    document["success"] = false.into();
    document
}

/// The T code an SDK or compiler message carries, as in `T0305: Room: ...`.
fn book_code(message: &str) -> Option<&str> {
    message.match_indices('T').find_map(|(at, _)| {
        let word = message.get(at..at + 5)?;
        let before = message[..at].chars().next_back();
        let after = message[at + 5..].chars().next();
        let alone = |edge: Option<char>| edge.is_none_or(|edge| !edge.is_alphanumeric());
        (word[1..].bytes().all(|byte| byte.is_ascii_digit()) && alone(before) && alone(after))
            .then_some(word)
    })
}

/// The names that contain `asked`, closest first, or when none does, those a slip or two away.
pub(crate) fn nearest<'a>(
    asked: &str,
    known: impl IntoIterator<Item = &'a str>,
    most: usize,
) -> Vec<&'a str> {
    let asked = asked.to_lowercase();
    // One spelling for a noun and its plural.
    let stem = asked
        .strip_suffix('s')
        .filter(|stem| stem.len() > 2)
        .unwrap_or(&asked);
    let mut rows: Vec<_> = known
        .into_iter()
        .filter_map(|name| {
            let candidate = name.to_lowercase();
            let short = candidate.rsplit("::").next().unwrap_or(&candidate);
            let distance = edit_distance(&asked, short);
            // A short name that happens to sit inside a longer word, as `at` does in `water`, says
            // nothing about it, and nor does one that differs in more than two letters of five.
            let within = !stem.is_empty() && short.contains(stem);
            (within || distance * 5 <= 2 * asked.chars().count().max(short.chars().count()))
                .then_some((!within, distance, name))
        })
        .collect();
    // Equal distances keep the order the names came in, so a caller puts the likelier first.
    rows.sort_by_key(|row| (row.0, row.1));
    let contained = rows.iter().filter(|row| !row.0).count();
    if contained > 0 {
        rows.truncate(contained);
    }
    let mut names: Vec<&str> = Vec::new();
    for (_, _, name) in rows {
        if names.len() < most && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Letters to add, drop, change or swap with a neighbour, the four slips of a typist.
pub(crate) fn edit_distance(left: &str, right: &str) -> usize {
    let (left, right): (Vec<char>, Vec<char>) = (left.chars().collect(), right.chars().collect());
    let mut rows: Vec<Vec<usize>> = vec![(0..=right.len()).collect()];
    for (a, letter) in left.iter().enumerate() {
        let mut row = vec![a + 1];
        for (b, other) in right.iter().enumerate() {
            let changed = rows[a][b] + usize::from(letter != other);
            let mut least = changed.min(rows[a][b + 1] + 1).min(row[b] + 1);
            if a > 0 && b > 0 && *letter == right[b - 1] && left[a - 1] == *other {
                least = least.min(rows[a - 1][b - 1] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    rows[left.len()][right.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(error: impl Into<Box<dyn Error>>) -> Value {
        document(error.into().as_ref())
    }

    #[test]
    fn every_refusal_has_one_shape() {
        let typed = told(Refusal::new("no-running-game", "nothing runs").with("folder", "g"));
        assert_eq!(
            typed,
            json!({"success": false, "error": "nothing runs", "error_code": "no-running-game", "folder": "g"})
        );
        assert_eq!(told("cargo failed")["error_code"], "refused");
        assert_eq!(told("T0305: Room: no")["error_code"], "T0305");
        assert_eq!(told("a.rs:2:1: T0617: bad")["error_code"], "T0617");
        let relayed = Refusal::told(json!({"error": "gone", "error_code": "no-game", "tick": 7}));
        assert_eq!(ending(&relayed), Ending::NoGame);
        assert_eq!(ending(&relayed.clone().misread()), Ending::CommandLine);
        assert_eq!(
            told(relayed),
            json!({"success": false, "error": "gone", "error_code": "no-game", "tick": 7})
        );
        let text: Box<dyn Error> = r#"{"error":"x","error_code":"no-running-game"}"#.into();
        assert_eq!(ending(text.as_ref()), Ending::NoGame);
        assert_eq!(told("see T03055 or AT0305")["error_code"], "refused");
        let file =
            told(json!({"code": "T0617", "message": "bad", "file": "a", "line": 2}).to_string());
        assert_eq!(
            file,
            json!({"success": false, "error": "bad", "error_code": "T0617", "file": "a", "line": 2})
        );
        let rows = json!([{"code": "E1", "message": "one"}, {"code": "E2", "message": "two"}]);
        let found = told(json!({"success": false, "findings": rows}).to_string());
        assert_eq!(found["error"], "one (and 1 more in `findings`)");
        assert_eq!(found["error_code"], "E1");
        assert_eq!(found["findings"], rows);
    }

    #[test]
    fn the_book_lists_every_code_and_ending_with_its_meaning() {
        let chapter = crate::book::chapter("errors").unwrap();
        for (code, meaning) in CODES {
            assert!(
                chapter.contains(&format!("| `{code}` | {meaning} |")),
                "{code}"
            );
        }
        for ending in Ending::ALL {
            let row = format!("| {} | {} |", ending.code(), ending.meaning());
            assert!(chapter.contains(&row), "{row}");
        }
    }

    #[test]
    fn the_nearest_names_are_near() {
        let known = [
            "status",
            "stop",
            "start",
            "entities",
            "entity",
            "thrum::Sprite",
        ];
        assert_eq!(nearest("strat", known, 1), ["start"]);
        assert_eq!(nearest("rnu", ["serve", "run", "new"], 3), ["run"]);
        assert_eq!(nearest("entit", known, 1), ["entity"]);
        assert_eq!(nearest("sprites", known, 1), ["thrum::Sprite"]);
        assert_eq!(nearest("zzzzzzzzzz", known, 3).len(), 0);
        let known = [
            "Detach::at",
            "Angle::cos",
            "open_sea",
            "water_model",
            "sun_clouds",
        ];
        assert_eq!(nearest("water", known, 5), ["water_model"]);
        assert_eq!(nearest("cloud", known, 5), ["sun_clouds"]);
        assert_eq!(nearest("weather", known, 5).len(), 0);
    }
}
