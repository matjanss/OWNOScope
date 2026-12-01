//! Keeping the computer from going to sleep while something long is running, and
//! keeping the screen on while the scope is watched.

/// What is held off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keep {
    /// The computer stays awake; the screen may still blank.
    Computer,
    /// The screen stays on.
    Screen,
}

/// Sleep or blanking is held off as long as this exists.
pub struct Awake {
    /// The program that holds off sleep, everywhere but on Windows.
    #[cfg(not(target_os = "windows"))]
    helper: std::process::Child,
    #[cfg(target_os = "windows")]
    keep: Keep,
}

#[cfg(not(target_os = "windows"))]
impl Awake {
    pub fn new(keep: Keep) -> Result<Awake, String> {
        use std::process::{Command, Stdio};
        // Each helper ends by itself when this program does, however it ends.
        let us = std::process::id().to_string();
        let wait: Vec<String> = if cfg!(target_os = "freebsd") {
            vec!["pwait".into(), us.clone()]
        } else {
            // Only the GNU tail can wait for a process.
            vec!["tail".into(), format!("--pid={us}"), "-f".into(), "/dev/null".into()]
        };
        let screen = keep == Keep::Screen;
        let reason = if screen { "Showing the scope" } else { "Logging readings" };
        // The programs that can do it, the best first.
        let mut helpers: Vec<Command> = Vec::new();
        if cfg!(target_os = "macos") {
            let mut c = Command::new("caffeinate");
            c.args([if screen { "-d" } else { "-i" }, "-w", &us]);
            helpers.push(c);
        } else if cfg!(target_os = "freebsd") {
            // No systemd. GNOME has its own locks.
            let mut c = Command::new("gnome-session-inhibit");
            c.args(["--inhibit", if screen { "idle" } else { "suspend" }]);
            c.args(["--app-id", "ownoscope", "--reason", reason]).args(&wait);
            helpers.push(c);
            // Other X desktops: start the screen saver's wait again and again. Under
            // Wayland that would reach only the programs shown through X.
            let x11 = std::env::var_os("DISPLAY").is_some() && std::env::var_os("WAYLAND_DISPLAY").is_none();
            if screen && x11 {
                let mut c = Command::new("sh");
                // `pwait` answers 124 when the time is up and the program still runs.
                let script = "xset s reset || exit 1; \
                              while pwait -t 50s \"$1\"; [ $? -eq 124 ]; do xset s reset; done";
                c.args(["-c", script, "sh", &us]);
                helpers.push(c);
            }
        } else {
            if screen {
                // GNOME blanks the screen regardless of systemd's locks.
                let mut c = Command::new("gnome-session-inhibit");
                c.args(["--inhibit", "idle", "--app-id", "ownoscope", "--reason", reason]).args(&wait);
                helpers.push(c);
            }
            let mut c = Command::new("systemd-inhibit");
            c.arg(if screen { "--what=idle" } else { "--what=sleep:idle" });
            c.args(["--who=OWNO Scope", &format!("--why={reason}")]).args(&wait);
            helpers.push(c);
        }
        let mut problem = String::from("nothing found that can hold it off");
        for mut command in helpers {
            command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            match command.spawn() {
                Ok(helper) => return Ok(Awake { helper }),
                Err(e) => problem = format!("{}: {e}", command.get_program().to_string_lossy()),
            }
        }
        Err(problem)
    }

    /// Whether it is still held off; the helper may have been refused.
    pub fn holds(&mut self) -> bool {
        matches!(self.helper.try_wait(), Ok(None))
    }
}

#[cfg(not(target_os = "windows"))]
impl Drop for Awake {
    fn drop(&mut self) {
        // The inhibitor has a child of its own, which ends the inhibitor when it ends:
        // ask it to stop first.
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let _ = std::process::Command::new("pkill").args(["-P", &self.helper.id().to_string()]).status();
        let _ = self.helper.kill();
        let _ = self.helper.wait();
    }
}

/// Windows keeps one state for each thread: all that is held, counted.
#[cfg(target_os = "windows")]
static HELD: [std::sync::atomic::AtomicUsize; 2] =
    [std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0)];

#[cfg(target_os = "windows")]
fn tell_windows() -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    use windows_sys::Win32::System::Power::{
        ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
    };
    let mut state = ES_CONTINUOUS;
    if HELD[0].load(SeqCst) > 0 {
        state |= ES_SYSTEM_REQUIRED;
    }
    if HELD[1].load(SeqCst) > 0 {
        state |= ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED;
    }
    // SAFETY: the call has no preconditions.
    unsafe { SetThreadExecutionState(state) != 0 }
}

#[cfg(target_os = "windows")]
impl Awake {
    /// Must be made and dropped on the same thread, which has to live as long.
    pub fn new(keep: Keep) -> Result<Awake, String> {
        HELD[keep as usize].fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let awake = Awake { keep };
        if tell_windows() { Ok(awake) } else { Err("Windows refused".into()) }
    }

    pub fn holds(&mut self) -> bool {
        true
    }
}

#[cfg(target_os = "windows")]
impl Drop for Awake {
    fn drop(&mut self) {
        HELD[self.keep as usize].fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        tell_windows();
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// Needs a session that may hold off sleep, so not part of the usual run.
    #[test]
    #[ignore]
    fn sleep_is_held_off_and_released() {
        let list = || {
            let out = std::process::Command::new("systemd-inhibit").arg("--list").output().unwrap();
            String::from_utf8_lossy(&out.stdout).contains("OWNO Scope")
        };
        let mut a = Awake::new(Keep::Computer).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(a.holds() && list());
        drop(a);
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(!list());
    }

    /// Needs a GNOME session.
    #[test]
    #[ignore]
    fn blanking_is_held_off_and_released() {
        let list = || {
            let out = std::process::Command::new("gnome-session-inhibit").arg("--list").output().unwrap();
            String::from_utf8_lossy(&out.stdout).contains("ownoscope")
        };
        let mut a = Awake::new(Keep::Screen).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(a.holds() && list());
        drop(a);
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(!list());
    }
}
