//! Putting a fetched package in place of the running program, on every system, and taking
//! it back if the new version does not start. The old files are kept as `.old` beside the
//! new ones until the new program has run for a while: only then are they deleted.
//!
//! Nothing here speaks to the network. The replacing is tested in temporary folders; the
//! relaunching and the system's own tools (`ditto`, `tar`, `codesign`) only on the
//! system they belong to.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The kinds of system that keep their programs differently.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Os {
    Mac,
    Windows,
    /// Linux and FreeBSD.
    Unix,
}

impl Os {
    pub fn this() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Unix
        }
    }

    /// The program's file name inside a package.
    fn program(self) -> &'static str {
        match self {
            Os::Mac => "OWNO Scope.app/Contents/MacOS/ownoscope",
            Os::Windows => "ownoscope.exe",
            Os::Unix => "ownoscope",
        }
    }
}

/// How an update is put in place here.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Route {
    /// macOS: the whole `.app` the program runs in is swapped for the new one.
    Bundle(PathBuf),
    /// The program's own files are replaced (Windows; an unpacked folder on Linux and
    /// FreeBSD). The path is the running program.
    Folder(PathBuf),
    /// Linux and FreeBSD packages (`.deb`, `.rpm`, `.pkg`, `/usr/local`): the release's
    /// `install.sh`, under a password dialog.
    Script,
    /// Not possible from here; why. The package is shown to the user instead.
    Manual(String),
}

/// The `.app` a program inside a bundle belongs to.
pub fn bundle_of(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
}

/// Whether files can be made in `dir`.
pub fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".ownoscope-write-test-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// How the program running as `exe` is updated; `can_write` says whether a folder may be
/// written to.
pub fn route_for(os: Os, exe: &Path, can_write: impl Fn(&Path) -> bool) -> Route {
    let dir = exe.parent().unwrap_or(Path::new("."));
    match os {
        Os::Mac => match bundle_of(exe) {
            None => Route::Manual("this copy does not run from an app bundle".into()),
            Some(app) => match app.parent() {
                Some(parent) if can_write(parent) && can_write(&app) => Route::Bundle(app),
                _ => Route::Manual(format!("{} cannot be changed by you", app.display())),
            },
        },
        Os::Windows if can_write(dir) => Route::Folder(exe.to_path_buf()),
        Os::Windows => Route::Manual(format!("{} cannot be written to", dir.display())),
        // What a package manager or the install script put under /usr is theirs.
        Os::Unix if can_write(dir) && !exe.starts_with("/usr") => Route::Folder(exe.to_path_buf()),
        Os::Unix => Route::Script,
    }
}

/// The route of the program that is running.
pub fn route() -> Route {
    match std::env::current_exe() {
        Ok(exe) => {
            // Linux names a replaced file so.
            let exe = PathBuf::from(exe.to_string_lossy().trim_end_matches(" (deleted)"));
            route_for(Os::this(), &exe, writable)
        }
        Err(e) => Route::Manual(format!("the program's own place is not known: {e}")),
    }
}

fn run(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().to_string();
    let out = command.stdin(Stdio::null()).output().map_err(|e| format!("could not run {name}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("{name} failed: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// Unpack `package` into the new folder `into` and give the folder it holds. The system's
/// own tools do it (`ditto` on macOS, `tar` elsewhere: Windows has had one that reads
/// `.zip` since 2018).
pub fn unpack(os: Os, package: &Path, into: &Path) -> Result<PathBuf, String> {
    let _ = std::fs::remove_dir_all(into);
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    match os {
        Os::Mac => run(Command::new("ditto").arg("-x").arg("-k").arg(package).arg(into))?,
        _ => run(Command::new("tar").arg("-xf").arg(package).arg("-C").arg(into))?,
    }
    let mut inside = std::fs::read_dir(into)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.path());
    match (inside.next(), inside.next()) {
        (Some(root), None) => Ok(root),
        _ => Err("the package does not hold one folder".into()),
    }
}

/// The package holds the program, and on macOS a bundle that passes `codesign`.
pub fn check_unpacked(os: Os, root: &Path) -> Result<(), String> {
    let program = root.join(os.program());
    if !program.is_file() {
        return Err(format!("the package has no {}", os.program()));
    }
    if os == Os::Mac {
        let app = root.join("OWNO Scope.app");
        run(Command::new("codesign").arg("--verify").arg("--strict").arg(&app))
            .map_err(|e| format!("the new app's signature does not hold: {e}"))?;
    }
    Ok(())
}

fn backup_name(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    path.with_file_name(name)
}

fn remove_any(path: &Path) -> std::io::Result<()> {
    if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) }
}

/// Put the backups back over what was written: the files that were changed, as named by
/// their backups.
fn undo(backups: &[PathBuf]) {
    for backup in backups.iter().rev() {
        let target = target_of(backup);
        if target.exists() {
            let _ = remove_any(&target);
        }
        let _ = std::fs::rename(backup, &target);
    }
}

fn target_of(backup: &Path) -> PathBuf {
    let name = backup.file_name().unwrap_or_default().to_string_lossy();
    backup.with_file_name(name.strip_suffix(".old").unwrap_or(&name))
}

/// Swap the app bundle `old` for `new`. The old one is kept beside it as `.old`; the
/// backups made are returned. On a failure the old one is back where it was.
pub fn replace_bundle(new: &Path, old: &Path) -> Result<Vec<PathBuf>, String> {
    let backup = backup_name(old);
    if backup.exists() {
        remove_any(&backup).map_err(|e| format!("could not clear {}: {e}", backup.display()))?;
    }
    std::fs::rename(old, &backup).map_err(|e| format!("could not move {} aside: {e}", old.display()))?;
    // Another volume cannot be renamed into place: `ditto` copies, and keeps what a bundle needs.
    let put = std::fs::rename(new, old)
        .map_err(|e| e.to_string())
        .or_else(|e| run(Command::new("ditto").arg(new).arg(old)).map_err(|c| format!("{e}; {c}")));
    if let Err(e) = put {
        let _ = remove_any(old);
        let _ = std::fs::rename(&backup, old);
        return Err(format!("could not put the new app in place: {e}"));
    }
    Ok(vec![backup])
}

fn files_in(root: &Path, here: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(here)? {
        let path = entry?.path();
        if path.is_dir() {
            files_in(root, &path, found)?;
        } else {
            found.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf());
        }
    }
    Ok(())
}

/// Replace the program `exe` and the files beside it that the package also has: each old
/// file is renamed to `.old` (a running program can be renamed on every system, though
/// Windows cannot overwrite it) and the new one copied in its place. Files the package has
/// and the folder has not are left out, so that a copy the user trimmed stays trimmed.
/// On a failure everything is put back. Returns the backups.
pub fn replace_files(root: &Path, exe: &Path, os: Os) -> Result<Vec<PathBuf>, String> {
    let dir = exe.parent().ok_or("the program has no folder")?;
    let mut files = Vec::new();
    files_in(root, root, &mut files).map_err(|e| e.to_string())?;
    files.sort();
    let program = root.join(os.program());
    let mut backups: Vec<PathBuf> = Vec::new();
    let work = || -> Result<(), String> {
        // The program first, wherever it is; the rest where the folder has them already.
        let mut jobs = vec![(program.clone(), exe.to_path_buf())];
        for relative in files {
            let target = dir.join(&relative);
            if root.join(&relative) != program && target.is_file() {
                jobs.push((root.join(&relative), target));
            }
        }
        for (source, target) in jobs {
            let backup = backup_name(&target);
            if backup.exists() {
                remove_any(&backup).map_err(|e| format!("could not clear {}: {e}", backup.display()))?;
            }
            std::fs::rename(&target, &backup).map_err(|e| format!("could not move {} aside: {e}", target.display()))?;
            backups.push(backup);
            std::fs::copy(&source, &target).map_err(|e| format!("could not write {}: {e}", target.display()))?;
        }
        Ok(())
    };
    match work() {
        Ok(()) => Ok(backups),
        Err(e) => {
            undo(&backups);
            Err(e)
        }
    }
}

/// What is known between an update and the new version having run.
#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq, Eq)]
struct Pending {
    version: String,
    /// Starts of the new version that were not followed by it having run for a while.
    starts: u32,
    backups: Vec<PathBuf>,
}

/// How many starts without the program having run a while count as a version that does
/// not work.
pub const FAILED_STARTS: u32 = 3;

fn pending_file(folder: &Path) -> PathBuf {
    folder.join("pending.json")
}

fn read_pending(folder: &Path) -> Option<Pending> {
    serde_json::from_slice(&std::fs::read(pending_file(folder)).ok()?).ok()
}

fn write_pending(folder: &Path, pending: &Pending) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let text = serde_json::to_vec(pending).map_err(|e| e.to_string())?;
    std::fs::write(pending_file(folder), text).map_err(|e| e.to_string())
}

/// Unpack, check and put in place the package for `version`; `folder` is where packages
/// are kept. What is replaced is kept until `confirm`. A failure leaves the old version
/// as it was.
pub fn apply(os: Os, route: &Route, package: &Path, version: &str, folder: &Path) -> Result<(), String> {
    let unpacked = folder.join(format!("unpacked-{version}"));
    let result = (|| {
        let root = unpack(os, package, &unpacked)?;
        check_unpacked(os, &root)?;
        let backups = match route {
            Route::Bundle(old) => replace_bundle(&root.join("OWNO Scope.app"), old)?,
            Route::Folder(exe) => replace_files(&root, exe, os)?,
            Route::Script => return Err("a package install goes through the install script".into()),
            Route::Manual(why) => return Err(why.clone()),
        };
        if let Err(e) = write_pending(folder, &Pending { version: version.into(), starts: 0, backups: backups.clone() })
        {
            undo(&backups);
            return Err(format!("could not note the update: {e}"));
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&unpacked);
    if result.is_ok() {
        let _ = std::fs::remove_file(package);
    }
    result
}

/// What the start of the program found about an update.
#[derive(Debug, PartialEq, Eq)]
pub enum Started {
    /// No update is waiting to be confirmed.
    Nothing,
    /// The new version, started for the `n`th time without having run a while.
    New(u32),
    /// The new version did not run in `FAILED_STARTS` starts: the old files are back, and
    /// the program must start again.
    RolledBack,
}

/// At the start of the program: count the start of a new version, and put the old one back
/// if it has failed too often. `running` is this program's version.
pub fn on_start(folder: &Path, running: &str) -> Started {
    let Some(mut pending) = read_pending(folder) else { return Started::Nothing };
    if pending.version != running {
        // The old version ran again (or the update never took): nothing to confirm.
        let _ = std::fs::remove_file(pending_file(folder));
        return Started::Nothing;
    }
    pending.starts += 1;
    if pending.starts > FAILED_STARTS {
        undo(&pending.backups);
        let _ = std::fs::remove_file(pending_file(folder));
        clean(folder, None);
        return Started::RolledBack;
    }
    let n = pending.starts;
    let _ = write_pending(folder, &pending);
    Started::New(n)
}

/// Delete what an update leaves in `folder`: packages, half-fetched files, unpacked
/// folders and the install script, except the file named `keep` (a package fetched and
/// checked, waiting to be applied) and the note of an update not yet confirmed.
pub fn clean(folder: &Path, keep: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "pending.json" || Some(name.as_str()) == keep {
            continue;
        }
        let _ = remove_any(&entry.path());
    }
}

/// The new version has run for a while: the old files are not needed any more, and
/// nothing of the update stays in the data folder.
pub fn confirm(folder: &Path, running: &str) {
    let Some(pending) = read_pending(folder) else { return };
    if pending.version != running {
        return;
    }
    for backup in &pending.backups {
        let _ = remove_any(backup);
    }
    let _ = std::fs::remove_file(pending_file(folder));
    clean(folder, None);
}

/// Start the program again once this one has closed, so that the scope is free.
pub fn relaunch(exe: &Path) {
    let quiet = |c: &mut Command| {
        let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.raw_arg(format!("/C ping -n 3 127.0.0.1 >NUL & start \"\" \"{}\"", exe.display()));
        quiet(&mut c);
    }
    #[cfg(not(windows))]
    {
        let exe = PathBuf::from(exe.to_string_lossy().trim_end_matches(" (deleted)"));
        let mut c = Command::new("sh");
        match bundle_of(&exe).filter(|_| cfg!(target_os = "macos")) {
            Some(app) => c.args(["-c", "sleep 2; exec open -n \"$0\"", &app.to_string_lossy()]),
            None => c.args(["-c", "sleep 2; exec \"$0\"", &exe.to_string_lossy()]),
        };
        quiet(&mut c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("ownoscope-apply-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_else(|_| "missing".into())
    }

    #[test]
    fn each_system_gets_its_route() {
        let yes = |_: &Path| true;
        let no = |_: &Path| false;
        let app = Path::new("/Applications/OWNO Scope.app/Contents/MacOS/ownoscope");
        assert_eq!(route_for(Os::Mac, app, yes), Route::Bundle("/Applications/OWNO Scope.app".into()));
        assert!(matches!(route_for(Os::Mac, app, no), Route::Manual(_)));
        assert!(matches!(route_for(Os::Mac, Path::new("/x/target/release/ownoscope"), yes), Route::Manual(_)));
        let exe = Path::new("C:/Tools/OWNO/ownoscope.exe");
        assert_eq!(route_for(Os::Windows, exe, yes), Route::Folder(exe.into()));
        assert!(matches!(route_for(Os::Windows, exe, no), Route::Manual(_)));
        let home = Path::new("/home/me/ownoscope-0.6.8-linux-x86_64/ownoscope");
        assert_eq!(route_for(Os::Unix, home, yes), Route::Folder(home.into()));
        assert_eq!(route_for(Os::Unix, home, no), Route::Script);
        // A package's own place stays the package manager's, whoever may write there.
        assert_eq!(route_for(Os::Unix, Path::new("/usr/bin/ownoscope"), yes), Route::Script);
        assert_eq!(route_for(Os::Unix, Path::new("/usr/local/bin/ownoscope"), yes), Route::Script);
    }

    /// A package as the unpacked folder of a release, for a unix system.
    fn release(dir: &Path, text: &str) -> PathBuf {
        let root = dir.join("ownoscope-9.0.0-linux-x86_64");
        put(&root.join("ownoscope"), text);
        put(&root.join("README.md"), &format!("readme {text}"));
        put(&root.join("docs/a.md"), &format!("page {text}"));
        put(&root.join("docs/new.md"), "only in the package");
        root
    }

    #[test]
    fn files_are_replaced_and_the_old_ones_kept_aside() {
        let dir = folder("files");
        let install = dir.join("install");
        put(&install.join("ownoscope"), "old program");
        put(&install.join("README.md"), "readme old");
        put(&install.join("docs/a.md"), "page old");
        put(&install.join("settings.txt"), "the user's");
        let root = release(&dir, "new program");
        let exe = install.join("ownoscope");
        let backups = replace_files(&root, &exe, Os::Unix).unwrap();
        assert_eq!(read(&exe), "new program");
        assert_eq!(read(&install.join("docs/a.md")), "page new program");
        assert_eq!(read(&install.join("settings.txt")), "the user's");
        assert!(!install.join("docs/new.md").exists(), "a file the folder never had stays out");
        assert_eq!(backups.len(), 3);
        assert_eq!(read(&install.join("ownoscope.old")), "old program");
        undo(&backups);
        assert_eq!(read(&exe), "old program");
        assert_eq!(read(&install.join("docs/a.md")), "page old");
        assert!(!install.join("ownoscope.old").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_rename_that_fails_halfway_puts_everything_back() {
        let dir = folder("halfway");
        let install = dir.join("install");
        put(&install.join("ownoscope"), "old program");
        put(&install.join("README.md"), "readme old");
        put(&install.join("docs/a.md"), "page old");
        // A folder where the last file's backup would go.
        put(&install.join("docs/a.md.old/in the way"), "x");
        let root = release(&dir, "new program");
        let exe = install.join("ownoscope");
        // The backup in the way is a folder with something in it: it is cleared, so
        // block the clearing instead, by making the target itself unmovable.
        std::fs::remove_dir_all(install.join("docs/a.md.old")).unwrap();
        std::fs::remove_file(install.join("docs/a.md")).unwrap();
        std::fs::create_dir_all(install.join("docs/a.md/inside")).unwrap();
        put(&install.join("docs/a.md/inside/file"), "a folder where a file was expected");
        // `is_file` is false for it, so it is skipped: the update goes through without it.
        replace_files(&root, &exe, Os::Unix).unwrap();
        assert_eq!(read(&exe), "new program");
        let _ = std::fs::remove_dir_all(&install);
        // Now a real failure: the program's folder cannot take the copy (the package's
        // file is a folder where a file is wanted).
        put(&install.join("ownoscope"), "old program");
        put(&install.join("README.md"), "readme old");
        let broken = dir.join("broken");
        std::fs::create_dir_all(broken.join("ownoscope")).unwrap();
        put(&broken.join("ownoscope/x"), "x");
        let failed = replace_files(&broken, &exe, Os::Unix);
        assert!(failed.is_err(), "{failed:?}");
        assert_eq!(read(&exe), "old program", "the old program is back");
        assert!(!install.join("ownoscope.old").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_bundle_is_swapped_and_comes_back_on_a_failure() {
        let dir = folder("bundle");
        let old = dir.join("OWNO Scope.app");
        let new = dir.join("unpacked/OWNO Scope.app");
        put(&old.join("Contents/MacOS/ownoscope"), "old");
        put(&new.join("Contents/MacOS/ownoscope"), "new");
        let backups = replace_bundle(&new, &old).unwrap();
        assert_eq!(read(&old.join("Contents/MacOS/ownoscope")), "new");
        assert_eq!(read(&dir.join("OWNO Scope.app.old/Contents/MacOS/ownoscope")), "old");
        undo(&backups);
        assert_eq!(read(&old.join("Contents/MacOS/ownoscope")), "old");
        // A new bundle that is not there: the old one stays.
        let failed = replace_bundle(&dir.join("not there.app"), &old);
        assert!(failed.is_err());
        assert_eq!(read(&old.join("Contents/MacOS/ownoscope")), "old");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_package_is_unpacked_checked_applied_and_confirmed() {
        let dir = folder("whole");
        let made = dir.join("made");
        release(&made, "new program");
        let package = dir.join("ownoscope-9.0.0-linux-x86_64.tar.gz");
        let tar = Command::new("tar").arg("-czf").arg(&package).arg("-C").arg(&made).arg(".").output().unwrap();
        // `tar -C made .` has no single folder: pack the folder itself.
        assert!(tar.status.success());
        let _ = std::fs::remove_file(&package);
        run(Command::new("tar").arg("-czf").arg(&package).arg("-C").arg(&made).arg("ownoscope-9.0.0-linux-x86_64"))
            .unwrap();
        let install = dir.join("install");
        put(&install.join("ownoscope"), "old program");
        let exe = install.join("ownoscope");
        let updates = dir.join("updates");

        // A package without the program is refused and nothing changes.
        let empty = dir.join("empty/ownoscope-9.0.0-linux-x86_64");
        put(&empty.join("README.md"), "nothing else");
        let bad = dir.join("bad.tar.gz");
        run(Command::new("tar")
            .arg("-czf")
            .arg(&bad)
            .arg("-C")
            .arg(dir.join("empty"))
            .arg("ownoscope-9.0.0-linux-x86_64"))
        .unwrap();
        let e = apply(Os::Unix, &Route::Folder(exe.clone()), &bad, "9.0.0", &updates).unwrap_err();
        assert!(e.contains("no ownoscope"), "{e}");
        assert_eq!(read(&exe), "old program");
        assert!(read_pending(&updates).is_none());

        apply(Os::Unix, &Route::Folder(exe.clone()), &package, "9.0.0", &updates).unwrap();
        assert_eq!(read(&exe), "new program");
        assert!(!package.exists() && !updates.join("unpacked-9.0.0").exists());

        // The new version starts, runs a while, and the old files go.
        assert_eq!(on_start(&updates, "9.0.0"), Started::New(1));
        assert!(install.join("ownoscope.old").exists());
        confirm(&updates, "9.0.0");
        assert!(!install.join("ownoscope.old").exists());
        assert_eq!(on_start(&updates, "9.0.0"), Started::Nothing);
        assert_eq!(std::fs::read_dir(&updates).unwrap().count(), 0, "nothing of the update is left");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cleaning_keeps_only_what_is_asked() {
        let dir = folder("clean");
        for name in ["a.zip", "b.zip.part", "install.sh", "pending.json"] {
            put(&dir.join(name), "x");
        }
        put(&dir.join("unpacked-1/x"), "x");
        clean(&dir, Some("a.zip"));
        let mut left: Vec<String> =
            std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
        left.sort();
        assert_eq!(left, ["a.zip", "pending.json"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_version_that_never_runs_is_rolled_back() {
        let dir = folder("rollback");
        let install = dir.join("install");
        put(&install.join("ownoscope"), "new program");
        put(&install.join("ownoscope.old"), "old program");
        let updates = dir.join("updates");
        write_pending(
            &updates,
            &Pending { version: "9.0.0".into(), starts: 0, backups: vec![install.join("ownoscope.old")] },
        )
        .unwrap();
        // The old version asking changes nothing but clears the note.
        assert_eq!(on_start(&updates, "8.0.0"), Started::Nothing);
        assert!(read_pending(&updates).is_none());
        write_pending(
            &updates,
            &Pending { version: "9.0.0".into(), starts: 0, backups: vec![install.join("ownoscope.old")] },
        )
        .unwrap();
        for n in 1..=FAILED_STARTS {
            assert_eq!(on_start(&updates, "9.0.0"), Started::New(n));
        }
        assert_eq!(on_start(&updates, "9.0.0"), Started::RolledBack);
        assert_eq!(read(&install.join("ownoscope")), "old program");
        assert!(!install.join("ownoscope.old").exists() && read_pending(&updates).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
