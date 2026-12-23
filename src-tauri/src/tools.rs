//! De meegeleverde programma's (yt-dlp, ffmpeg, Deno) vinden, starten en stoppen.
use std::collections::{HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Mutex;
use std::time::Duration;

static RUNNING: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

/// Pad van een programma in de map `tools` naast de app (tijdens ontwikkelen: in de projectmap).
pub fn tool(name: &str) -> PathBuf {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("tools").join(&file)));
    match beside {
        Some(path) if path.exists() => path,
        _ if cfg!(debug_assertions) => PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../tools")).join(file),
        other => other.unwrap_or_else(|| PathBuf::from(file)),
    }
}

pub fn command(name: &str) -> Command {
    let mut cmd = Command::new(tool(name));
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: geen zwart venster
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd
}

/// Stopt ook de kinderen: yt-dlp draait onder een eigen opstarter en roept zelf ffmpeg aan.
fn kill_tree(pid: u32) {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("taskkill");
        cmd.args(["/T", "/F", "/PID", &pid.to_string()]).creation_flags(0x0800_0000);
        cmd
    };
    #[cfg(unix)]
    let mut cmd = {
        let mut cmd = Command::new("kill");
        cmd.args(["-KILL", "--", &format!("-{pid}")]);
        cmd
    };
    let _ = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

pub fn kill_all() {
    let pids: Vec<u32> = RUNNING.lock().unwrap().iter().flatten().copied().collect();
    pids.into_iter().for_each(kill_tree);
}

pub enum Outcome {
    /// Gelukt of niet, met de laatste regels uitvoer.
    Done(bool, Vec<String>),
    Stopped,
}

/// Start een programma, geeft elke regel uitvoer door en stopt het zodra `stop` waar wordt.
pub fn run(mut cmd: Command, stop: &dyn Fn() -> bool, mut on_line: impl FnMut(&str)) -> std::io::Result<Outcome> {
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let pid = child.id();
    RUNNING.lock().unwrap().get_or_insert_default().insert(pid);

    let (tx, rx) = mpsc::channel();
    let streams: [Box<dyn Read + Send>; 2] =
        [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
    for stream in streams {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut line = Vec::new();
            while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                if tx.send(String::from_utf8_lossy(&line).trim_end().to_string()).is_err() {
                    break;
                }
                line.clear();
            }
        });
    }
    drop(tx);

    let mut tail = VecDeque::new();
    let mut stopped = false;
    loop {
        if !stopped && stop() {
            stopped = true;
            kill_tree(pid);
            break;
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                on_line(&line);
                tail.push_back(line);
                if tail.len() > 40 {
                    tail.pop_front();
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait();
    RUNNING.lock().unwrap().get_or_insert_default().remove(&pid);
    Ok(if stopped { Outcome::Stopped } else { Outcome::Done(status?.success(), tail.into()) })
}
