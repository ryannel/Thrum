use super::super::{TestGame, restart::Restart};

#[cfg(any(target_os = "macos", target_os = "ios"))]
type SendEntry = Box<dyn FnMut(&str) + Send>;
#[cfg(target_arch = "wasm32")]
type SendEntry = Box<dyn FnMut(&str)>;

pub(super) struct Report {
    seen: Option<(u64, u64)>,
    send: SendEntry,
}

impl Report {
    pub(super) fn new(send: SendEntry) -> Self {
        Self { seen: None, send }
    }

    pub(super) fn publish(&mut self, game: &TestGame) {
        let state = &game.authority.state;
        let key = (game.runtime.timeline(), state.scene_entry);
        if self.seen == Some(key) {
            return;
        }
        self.seen = Some(key);
        if let Some(record) = Restart::record(game) {
            (self.send)(&record);
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) fn read(path: &std::ffi::OsStr) -> Option<Restart> {
    Restart::read(&std::fs::read_to_string(path).ok()?)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) fn write(path: &std::path::Path, value: &str) {
    let temporary = path.with_extension("writing");
    let result = std::fs::write(&temporary, value).and_then(|()| std::fs::rename(temporary, path));
    if let Err(error) = result {
        use std::io::Write as _;
        let _reported = writeln!(
            std::io::stderr().lock(),
            "scene entry could not be reported: {error}"
        );
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) fn input(folder: &std::path::Path, events: &super::hosted::SharedInput) {
    use super::hosted::DeviceEvent;
    let path = folder.join("input.request");
    let Ok(data) = std::fs::read_to_string(&path) else {
        return;
    };
    if std::fs::remove_file(&path).is_err() {
        return;
    }
    for line in data.lines() {
        let Some((action, key)) = line.split_once(' ') else {
            continue;
        };
        #[cfg(all(feature = "ui", feature = "multiplayer"))]
        if action == "paste" {
            events
                .lock()
                .expect("SDK proof input")
                .push(DeviceEvent::Interface(thrum_ui::Event::Text(
                    key.to_owned(),
                    thrum_ui::TextSource::Paste,
                )));
            continue;
        }
        let key = match key {
            "D" => crate::Key::D,
            "A" => crate::Key::A,
            "F" => crate::Key::F,
            "C" => crate::Key::C,
            "H" => crate::Key::H,
            "J" => crate::Key::J,
            "Y" => crate::Key::Y,
            "B" => crate::Key::B,
            _ => continue,
        };
        if let Some(pressed) = match action {
            "down" => Some(true),
            "up" => Some(false),
            _ => None,
        } {
            events
                .lock()
                .expect("SDK proof input")
                .push(DeviceEvent::Key(key, pressed));
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(super) fn witness_path(
    folder: &std::path::Path,
    request: &str,
    tick: u64,
) -> Option<std::path::PathBuf> {
    let name = std::fs::read_to_string(folder.join(request)).ok()?;
    (!name.is_empty()
        && name.len() <= 80
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
    .then(|| folder.join(format!("{name}.world-{tick}.json")))
}
