//! A headless Chrome the tool drives itself, over Chrome's debugging pipe.
//!
//! The pipe needs no port and no `WebSocket`: Chrome reads commands on descriptor 3 and answers on
//! descriptor 4, each message a line of JSON that ends in a zero byte.

use crate::fs::Run as _;
use std::{
    io::{BufRead as _, BufReader, Write as _},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::Result;

/// Longer than the longest capture, which one command waits for.
const SILENCE: Duration = Duration::from_secs(60);

pub(super) struct Chrome {
    child: Child,
    commands: Option<ChildStdin>,
    replies: mpsc::Receiver<Value>,
    serial: u64,
    page: String,
}

/// A headless Chrome with this profile and its debugging pipe on the child's own input and output.
/// Chrome quits when that pipe closes, so it never outlives the tool, not even one that is killed.
pub(crate) fn headless(profile: &Path) -> Command {
    let program = if cfg!(target_os = "macos") {
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    } else {
        "google-chrome"
    };
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", r#"exec "$0" "$@" 3<&0 4>&1 </dev/null >/dev/null"#])
        .arg(program)
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--headless=new",
            "--remote-debugging-pipe",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-backgrounding-occluded-windows",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    command
}

impl Chrome {
    /// Open a browser with one blank page large enough for a canvas of `extent`.
    pub(super) fn open(profile: &Path, [width, height]: [u32; 2]) -> Result<Self> {
        let mut child = headless(profile)
            .arg("--force-device-scale-factor=1")
            .arg(format!("--window-size={width},{}", height + 200))
            .arg("about:blank")
            .stderr(Stdio::null())
            .start()?;
        let commands = child.stdin.take();
        let mut output = BufReader::new(child.stdout.take().expect("piped output"));
        let (send, replies) = mpsc::channel();
        thread::spawn(move || {
            let mut message = Vec::new();
            while output
                .read_until(0, &mut message)
                .is_ok_and(|read| read > 0)
            {
                message.pop();
                if let Ok(value) = serde_json::from_slice(&message)
                    && send.send(value).is_err()
                {
                    break;
                }
                message.clear();
            }
        });
        let mut chrome = Self {
            child,
            commands,
            replies,
            serial: 0,
            page: String::new(),
        };
        let targets = chrome.call("Target.getTargets", &json!({}))?;
        let page = targets["targetInfos"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|target| target["type"] == "page")
            .ok_or("Chrome opened no page")?;
        let attached = chrome.call(
            "Target.attachToTarget",
            &json!({"targetId": page["targetId"], "flatten": true}),
        )?;
        attached["sessionId"]
            .as_str()
            .ok_or("Chrome gave no page session")?
            .clone_into(&mut chrome.page);
        chrome.call("Page.enable", &json!({}))?;
        Ok(chrome)
    }

    /// Run a script in the next page before any of its own.
    pub(super) fn before_page(&mut self, source: &str) -> Result<()> {
        self.call(
            "Page.addScriptToEvaluateOnNewDocument",
            &json!({"source": source}),
        )
        .map(drop)
    }

    pub(super) fn visit(&mut self, url: &str) -> Result<()> {
        let reply = self.call("Page.navigate", &json!({"url": url}))?;
        match reply["errorText"].as_str() {
            Some(error) => Err(format!("Chrome could not open {url}: {error}").into()),
            None => Ok(()),
        }
    }

    /// The value of an expression in the page, waiting for it if it is a promise.
    pub(super) fn evaluate(&mut self, expression: &str) -> Result<Value> {
        let mut reply = self.call(
            "Runtime.evaluate",
            &json!({"expression": expression, "awaitPromise": true, "returnByValue": true}),
        )?;
        if let Some(thrown) = reply.get("exceptionDetails") {
            let why = thrown["exception"]["description"]
                .as_str()
                .or(thrown["exception"]["value"].as_str())
                .or(thrown["text"].as_str())
                .unwrap_or("unknown error");
            return Err(format!("the capture page failed: {why}").into());
        }
        Ok(reply["result"]["value"].take())
    }

    fn call(&mut self, method: &str, params: &Value) -> Result<Value> {
        self.serial += 1;
        let mut message = json!({"id": self.serial, "method": method, "params": params});
        if !self.page.is_empty() {
            message["sessionId"] = self.page.clone().into();
        }
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        let commands = self.commands.as_mut().expect("an open browser");
        commands
            .write_all(&bytes)
            .and_then(|()| commands.flush())
            .map_err(|error| format!("Chrome closed before {method}: {error}"))?;
        let started = Instant::now();
        loop {
            let left = SILENCE.saturating_sub(started.elapsed());
            let mut reply = self
                .replies
                .recv_timeout(left)
                .map_err(|error| match error {
                    mpsc::RecvTimeoutError::Timeout => format!("Chrome did not answer {method}"),
                    mpsc::RecvTimeoutError::Disconnected => {
                        format!("Chrome closed before it answered {method}")
                    }
                })?;
            if reply["id"] == self.serial {
                return match reply.get("error") {
                    Some(error) => Err(format!("Chrome refused {method}: {error}").into()),
                    None => Ok(reply["result"].take()),
                };
            }
        }
    }
}

impl Drop for Chrome {
    fn drop(&mut self) {
        // Chrome stops its own renderers when the pipe closes. Then its profile can be removed.
        drop(self.commands.take());
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(3) {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(Duration::from_millis(12));
        }
        let _stopped = self.child.kill();
        let _waited = self.child.wait();
    }
}
