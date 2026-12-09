use super::Result;
use rustix::process::{kill_process_group, Pid, Signal};
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;
pub struct Session {
    child: Option<Child>,
    lines: Option<Receiver<String>>,
}
impl Session {
    pub fn new() -> Self {
        Self {
            child: None,
            lines: None,
        }
    }
    pub fn play(&mut self, id: &str, position: usize) -> Result<()> {
        self.stop();
        let mut child = Command::new(std::env::current_exe()?)
            .args(["--worker", id, &position.to_string()])
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = mpsc::sync_channel(32);
        std::thread::spawn(move || {
            for l in BufReader::new(stderr).lines().map_while(|r| r.ok()) {
                let _ = tx.try_send(l);
            }
        });
        self.child = Some(child);
        self.lines = Some(rx);
        Ok(())
    }
    pub fn poll(&mut self) -> Option<String> {
        let mut msg = self.lines.as_ref().and_then(|rx| rx.try_iter().last());
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                self.child = None;
                if msg.is_none() {
                    msg = Some(if status.success() {
                        "Playback finished".into()
                    } else {
                        "Playback finished with errors".into()
                    });
                }
            }
        }
        msg
    }
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            if !matches!(child.try_wait(), Ok(Some(_))) {
                if let Some(group) = Pid::from_raw(child.id() as i32) {
                    let _ = kill_process_group(group, Signal::TERM);
                    // Keep the leader unreaped until group cleanup is complete; its PID cannot be reused.
                    std::thread::sleep(Duration::from_millis(180));
                    let _ = kill_process_group(group, Signal::KILL);
                }
                let _ = child.wait();
            }
        }
        self.lines = None;
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}
