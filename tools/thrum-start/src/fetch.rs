//! Bring a part of a [release](super::release) to this computer.

use std::{
    env, fs,
    io::{self, IsTerminal as _},
    path::Path,
    process::{Command, Stdio},
};

use super::release::{RELEASE, Release, Result, lines};

/// Says of Cargo's copy of the crate where it came from, and its folder.
pub(crate) const CRATE: &str = "crate.txt";

/// One download.
pub(crate) struct Part<'a> {
    pub(crate) bytes: u64,
    sha256: &'a str,
    file: &'a str,
}

impl Release {
    /// The release a folder in `~/.thrum` is for.
    pub(crate) fn at(folder: &Path) -> Option<Self> {
        let says = fs::read_to_string(folder.join(RELEASE)).ok()?;
        Some(Self {
            folder: folder.to_owned(),
            says,
        })
    }

    /// What is known of where Cargo got the crate: `source`, `checksum` or `package`, its folder.
    pub(crate) fn from(&self, word: &str) -> Option<String> {
        let says = fs::read_to_string(self.folder.join(CRATE)).ok()?;
        lines(&says, word).next().map(str::to_owned)
    }

    /// The download of a name, if this release has it.
    pub(crate) fn part(&self, name: &str) -> Option<Part<'_>> {
        lines(&self.says, "part").find_map(|line| {
            let mut parts = line.split(' ');
            (parts.next() == Some(name)).then_some(())?;
            Some(Part {
                bytes: parts.next()?.parse().ok()?,
                sha256: parts.next()?,
                file: parts.next()?,
            })
        })
    }

    /// Fetch a download and put it in `place`, whole or not at all. `unpack` gets the file and the
    /// folder to fill.
    pub(crate) fn fetch(
        &self,
        name: &str,
        place: &Path,
        unpack: impl FnOnce(&Path, &Path) -> Result<()>,
    ) -> Result<()> {
        let version = self.version();
        let part = self
            .part(name)
            .ok_or_else(|| format!("{version} has no download called {name}"))?;
        self.bring(name, place, |incoming| {
            let archive = incoming.join(part.file);
            self.download(&part, &archive)?;
            if sha256(&archive)? != part.sha256 {
                return Err(format!(
                    "the download is not what {version} was released with. Try once more. If it repeats, something on the way changes files"
                ));
            }
            let whole = incoming.join("whole");
            fs::create_dir(&whole).map_err(|why| self.unwritten(&why))?;
            unpack(&archive, &whole)?;
            Ok(whole)
        })
    }

    /// Fetch a file with the system's own program, which knows the person's proxy and certificates.
    fn download(&self, part: &Part<'_>, to: &Path) -> Result<()> {
        let own = env::var("THRUM_DOWNLOADS").ok();
        let from = own.filter(|from| !from.is_empty());
        let from = from.unwrap_or_else(|| self.line("downloads").to_owned());
        let mut address = format!("{}/{}", from.trim_end_matches('/'), part.file);
        let mut curl = Command::new("curl");
        curl.args(["--fail", "--location"]).stdin(Stdio::null());
        // A folder does as well as a server: a disk that was handed over, or a mirror.
        if from.starts_with('/') {
            address.insert_str(0, "file://");
        } else {
            curl.args(["--retry", "3", "--retry-all-errors", "--retry-delay", "1"]);
        }
        curl.arg("--output").arg(to).arg(&address);
        let failed = if part.bytes > 1 << 20 && io::stderr().is_terminal() {
            let done = curl.arg("--progress-bar").status();
            done.map(|done| (!done.success()).then(String::new))
        } else {
            let done = curl.args(["--silent", "--show-error"]).output();
            done.map(|done| {
                let said = String::from_utf8_lossy(&done.stderr).into_owned();
                (!done.status.success()).then_some(said)
            })
        };
        let failed = failed.map_err(|why| format!("could not start curl: {why}"))?;
        failed.map_or(Ok(()), |why| {
            // It says the same of each try.
            let why = why.lines().last().unwrap_or("curl stopped");
            Err(format!("could not download {address}: {why}"))
        })
    }
}

/// A file's SHA-256, by the program every Mac and most Linux systems have.
fn sha256(file: &Path) -> Result<String> {
    let mut sum = Command::new("shasum");
    let said = sum.args(["-a", "256"]).arg(file).output();
    let said = said.map_err(|why| format!("could not start shasum: {why}"))?;
    let said = String::from_utf8_lossy(&said.stdout);
    Ok(said.split(' ').next().unwrap_or_default().to_owned())
}
