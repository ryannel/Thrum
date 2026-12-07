use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::PathBuf,
    sync::mpsc::SyncSender,
};

use serde::{Deserialize, Serialize};
use thrum_transport::Ticket;

use super::{CloudConfig, Reservation};
use crate::http::Refusal;

pub(super) type Creator = SyncSender<Result<Ticket, Refusal>>;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Directory {
    version: u8,
    project: String,
    compute: std::net::SocketAddr,
    supervisor: std::net::SocketAddr,
    launches: Vec<Reservation>,
}

pub(super) struct Store {
    path: PathBuf,
    _lock: File,
    directory: Directory,
    creators: HashMap<String, Creator>,
}

fn private_file(path: &std::path::Path, truncate: bool) -> io::Result<File> {
    let mut file = OpenOptions::new();
    file.read(true).write(true).create(true).truncate(truncate);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        file.mode(0o600);
    }
    file.open(path)
}

impl Store {
    pub(super) fn open(config: &CloudConfig) -> io::Result<Self> {
        let path = &config.directory;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
            builder.mode(0o700);
            if path.exists() && fs::metadata(path)?.permissions().mode() & 0o077 != 0 {
                return Err(io::Error::other(
                    "match directory must be private (mode 0700)",
                ));
            }
        }
        match builder.create(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let lock = private_file(&path.join("lock"), false)?;
        lock.try_lock().map_err(io::Error::other)?;
        let directory = match File::open(path.join("directory.json")) {
            Ok(file) => serde_json::from_reader(file).map_err(io::Error::other)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Directory {
                version: 1,
                project: config.project.clone(),
                compute: config.compute,
                supervisor: config.supervisor,
                launches: Vec::new(),
            },
            Err(error) => return Err(error),
        };
        if directory.version != 1
            || directory.project != config.project
            || directory.compute != config.compute
            || directory.supervisor != config.supervisor
            || directory.launches.iter().any(|entry| !entry.valid())
        {
            return Err(io::Error::other("incompatible match directory"));
        }
        Ok(Self {
            path: path.clone(),
            _lock: lock,
            directory,
            creators: HashMap::new(),
        })
    }

    pub(super) fn entries(&self) -> &[Reservation] {
        &self.directory.launches
    }

    pub(super) fn can_publish(&self, launch: &Reservation) -> bool {
        !launch.expired() && self.creators.contains_key(&launch.name)
    }

    pub(super) fn abandon(&mut self, name: &str) {
        drop(self.creators.remove(name));
    }

    fn commit(&mut self, next: Directory) -> io::Result<()> {
        let temporary = self.path.join("directory.next");
        let mut file = private_file(&temporary, true)?;
        serde_json::to_writer(&mut file, &next)?;
        file.flush()?;
        file.sync_all()?;
        fs::rename(temporary, self.path.join("directory.json"))?;
        self.directory = next;
        // The atomic rename is already visible. If syncing the directory fails,
        // fail the service closed rather than continue from an ambiguous commit.
        #[cfg(unix)]
        if let Err(error) = File::open(&self.path).and_then(|dir| dir.sync_all()) {
            drop(writeln!(
                io::stderr().lock(),
                "match directory could not be synced: {error}"
            ));
            std::process::abort();
        }
        Ok(())
    }

    pub(super) fn add(&mut self, launch: Reservation, creator: Creator) -> io::Result<()> {
        let mut next = self.directory.clone();
        let name = launch.name.clone();
        next.launches.push(launch);
        self.commit(next)?;
        self.creators.insert(name, creator);
        Ok(())
    }

    pub(super) fn update(
        &mut self,
        name: &str,
        change: Option<Reservation>,
        answer: Option<Result<Ticket, Refusal>>,
    ) -> io::Result<()> {
        let mut next = self.directory.clone();
        let position = next
            .launches
            .iter()
            .position(|row| row.name == name)
            .expect("reserved launch");
        if let Some(row) = change {
            next.launches[position] = row;
        } else {
            next.launches.swap_remove(position);
        }
        self.commit(next)?;
        if let Some(answer) = answer
            && let Some(creator) = self.creators.remove(name)
        {
            drop(creator.try_send(answer));
        }
        Ok(())
    }
}
