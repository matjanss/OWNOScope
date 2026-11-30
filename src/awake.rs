//! Keeping the computer from going to sleep while something long is running. The
//! screen may still blank.

/// The computer stays awake as long as this exists.
pub struct Awake {
    /// The program that holds off sleep, on Linux and macOS.
    #[cfg(not(target_os = "windows"))]
    helper: std::process::Child,
}

#[cfg(not(target_os = "windows"))]
impl Awake {
    pub fn new() -> Result<Awake, String> {
        use std::process::{Command, Stdio};
        // Each helper ends by itself when this program does, however it ends.
        let us = std::process::id().to_string();
        let mut command;
        if cfg!(target_os = "macos") {
            command = Command::new("caffeinate");
            command.args(["-i", "-w", &us]);
        } else {
            command = Command::new("systemd-inhibit");
            command.args([
                "--what=sleep:idle",
                "--who=OWNO Scope",
                "--why=Logging readings",
                "tail",
                &format!("--pid={us}"),
                "-f",
                "/dev/null",
            ]);
        }
        let name = command.get_program().to_string_lossy().into_owned();
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let helper = command.spawn().map_err(|e| format!("{name}: {e}"))?;
        Ok(Awake { helper })
    }

    /// Whether sleep is still held off; the helper may have been refused.
    pub fn holds(&mut self) -> bool {
        matches!(self.helper.try_wait(), Ok(None))
    }
}

#[cfg(not(target_os = "windows"))]
impl Drop for Awake {
    fn drop(&mut self) {
        // The inhibitor has a child of its own, which ends the inhibitor when it ends:
        // ask it to stop first.
        #[cfg(target_os = "linux")]
        let _ = std::process::Command::new("pkill").args(["-P", &self.helper.id().to_string()]).status();
        let _ = self.helper.kill();
        let _ = self.helper.wait();
    }
}

#[cfg(target_os = "windows")]
impl Awake {
    /// Must be made and dropped on the same thread, which has to live as long.
    pub fn new() -> Result<Awake, String> {
        use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
        // SAFETY: the call has no preconditions.
        let before = unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        if before == 0 { Err("Windows refused".into()) } else { Ok(Awake {}) }
    }

    pub fn holds(&mut self) -> bool {
        true
    }
}

#[cfg(target_os = "windows")]
impl Drop for Awake {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Power::{ES_CONTINUOUS, SetThreadExecutionState};
        // SAFETY: the call has no preconditions.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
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
        let mut a = Awake::new().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(a.holds() && list());
        drop(a);
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(!list());
    }
}
