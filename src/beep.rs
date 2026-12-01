//! A short sound from the computer.

/// Make a sound, if the system has a way. Never waits for it to end.
pub fn beep() {
    #[cfg(target_os = "windows")]
    // SAFETY: the call has no preconditions.
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0xffff_ffff);
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::process::{Command, Stdio};
        let players: &[(&str, &[&str])] = if cfg!(target_os = "macos") {
            &[("afplay", &["/System/Library/Sounds/Ping.aiff"])]
        } else if cfg!(target_os = "freebsd") {
            &[
                ("canberra-gtk-play", &["-i", "bell"]),
                ("paplay", &["/usr/local/share/sounds/freedesktop/stereo/bell.oga"]),
                ("pw-play", &["/usr/local/share/sounds/freedesktop/stereo/bell.oga"]),
                // A short tone made by `sox`, where there is no sound theme.
                ("play", &["-q", "-n", "synth", "0.15", "sine", "880"]),
            ]
        } else {
            &[
                ("canberra-gtk-play", &["-i", "bell"]),
                ("paplay", &["/usr/share/sounds/freedesktop/stereo/bell.oga"]),
                ("pw-play", &["/usr/share/sounds/freedesktop/stereo/bell.oga"]),
            ]
        };
        for (program, args) in players {
            let started = Command::new(program)
                .args(*args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Ok(mut child) = started {
                // Collected on the side, so that it does not stay behind as a zombie.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return;
            }
        }
    }
}
