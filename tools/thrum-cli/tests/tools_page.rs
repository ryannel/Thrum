use std::{fs, path::PathBuf, process::Command};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("thrum-tools-{name}-{}", std::process::id()));
        fs::create_dir_all(path.join("target")).expect("create test project folder");
        Self(path)
    }

    fn tools(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_thrum"));
        command.current_dir(&self.0).arg("tools");
        command
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove test project folder");
    }
}

#[test]
fn no_running_game_explains_how_to_start_one() {
    let folder = Folder::new("absent");
    let output = folder.tools().output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("thrum run"));
    fs::write(folder.0.join("target/.thrum-tools"), "http://192.0.2.1:42").unwrap();
    assert!(!folder.tools().output().unwrap().status.success());
}

#[cfg(unix)]
#[test]
fn tools_opens_the_running_loopback_address() {
    use std::{
        io::{BufRead as _, BufReader, Write as _},
        net::{Ipv4Addr, TcpListener},
        os::unix::fs::PermissionsExt as _,
    };
    let folder = Folder::new("attached");
    let health = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let socket = health.local_addr().unwrap();
    let address = format!("http://{socket}");
    fs::write(folder.0.join("target/.thrum-tools"), &address).unwrap();
    let opener = folder.0.join("opener");
    let opened = folder.0.join("opened");
    fs::write(
        &opener,
        "#!/bin/sh\nprintf '%s\\n' \"$1\" >\"$THRUM_TOOLS_TEST_OPENED\"\n",
    )
    .unwrap();
    fs::set_permissions(&opener, fs::Permissions::from_mode(0o700)).unwrap();
    let server = std::thread::spawn(move || {
        let (mut client, _) = health.accept().unwrap();
        let mut first = String::new();
        let mut reader = BufReader::new(&mut client);
        reader.read_line(&mut first).unwrap();
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                break;
            }
        }
        assert_eq!(first, "GET /health HTTP/1.1\r\n");
        client
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 17\r\n\r\nThrum tools ready")
            .unwrap();
    });
    let result = folder
        .tools()
        .env("THRUM_BROWSER", opener)
        .env("THRUM_TOOLS_TEST_OPENED", &opened)
        .output()
        .unwrap();
    server.join().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read_to_string(opened).unwrap(), format!("{address}/\n"));
}
