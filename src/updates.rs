//! Whether a newer release is out. Only the number of the latest release is asked for,
//! and only when the user has agreed: nothing is downloaded or installed.

pub mod apply;

use std::time::Duration;

/// Where releases are downloaded from, by the user.
/// The project's main page.
pub const REPOSITORY: &str = "https://github.com/matjanss/OWNOScope";
pub const RELEASES: &str = "https://github.com/matjanss/OWNOScope/releases";
const LATEST: &str = "https://api.github.com/repos/matjanss/OWNOScope/releases/latest";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version([u32; 3]);

impl Version {
    /// Three numbers, with or without the `v` of a tag.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|p| p.parse().ok());
        let version = Version([parts.next()??, parts.next()??, parts.next()??]);
        parts.next().is_none().then_some(version)
    }

    /// The version that is running.
    pub fn running() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("the package version is three numbers")
    }

    /// The page of this release.
    pub fn page(self) -> String {
        format!("{RELEASES}/tag/v{self}")
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

/// Where the program asks, and where a package may come from. GitHub's, except in tests,
/// which stand a small server of their own in its place.
#[derive(Clone, Debug)]
pub struct Api {
    latest: String,
    list: String,
    /// Packages are fetched from addresses that start with this and nowhere else.
    downloads: String,
}

impl Api {
    pub fn github() -> Api {
        Api { latest: LATEST.into(), list: LIST.into(), downloads: format!("{RELEASES}/download/") }
    }

    #[cfg(test)]
    fn local(base: &str) -> Api {
        Api { latest: format!("{base}/latest"), list: format!("{base}/list"), downloads: format!("{base}/download/") }
    }
}

const LIST: &str = "https://api.github.com/repos/matjanss/OWNOScope/releases?per_page=20";

/// One file of a release.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

/// A release as far as the program needs it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Release {
    pub version: Version,
    /// Published as a pre-release (the numbering says which: 0.6.1 is one).
    pub prerelease: bool,
    /// The release notes, as written on the release's page.
    pub notes: String,
    pub assets: Vec<Asset>,
}

impl Release {
    fn from_json(json: &serde_json::Value) -> Result<Release, String> {
        let tag = json["tag_name"].as_str().ok_or("the answer names no release")?;
        let version = Version::parse(tag).ok_or_else(|| format!("{tag:?} is not a version number"))?;
        let assets = json["assets"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|a| {
                        Some(Asset {
                            name: a["name"].as_str()?.to_string(),
                            url: a["browser_download_url"].as_str()?.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Release {
            version,
            prerelease: json["prerelease"].as_bool().unwrap_or(false),
            notes: json["body"].as_str().unwrap_or("").replace('\r', "").trim().to_string(),
            assets,
        })
    }

    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }

    /// The package for this platform that the program fetches itself. Linux and FreeBSD
    /// are installed by `install.sh`, which chooses and fetches its own.
    pub fn package(&self, platform: &str) -> Option<&Asset> {
        let kind = if platform.starts_with("macos") || platform.starts_with("windows") { "zip" } else { "tar.gz" };
        self.asset(&format!("ownoscope-{}-{platform}.{kind}", self.version))
    }
}

/// The platform's name in the packages' file names.
pub fn own_platform() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("macos-arm64")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x86_64")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x86_64")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("linux-aarch64")
    } else if cfg!(all(target_os = "freebsd", target_arch = "x86_64")) {
        Some("freebsd15-x86_64")
    } else {
        None
    }
}

/// The newest release in the list GitHub gives, with or without pre-releases.
fn newest(answer: &[u8], prereleases: bool) -> Result<Release, String> {
    let json: serde_json::Value = serde_json::from_slice(answer).map_err(|e| format!("unreadable answer: {e}"))?;
    let list = json.as_array().ok_or("the answer is not a list of releases")?;
    list.iter()
        .filter(|r| r["draft"].as_bool() != Some(true))
        .filter_map(|r| Release::from_json(r).ok())
        .filter(|r| prereleases || !r.prerelease)
        .max_by_key(|r| r.version)
        .ok_or_else(|| "no release found".to_string())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).build().into()
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    agent()
        .get(url)
        // GitHub refuses requests that do not name a program.
        .header("User-Agent", "ownoscope")
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(limit).read_to_vec())
        .map_err(|e| e.to_string())
}

/// Ask GitHub for the newest release (a pre-release too, if asked). Blocks until done.
pub fn check(api: &Api, prereleases: bool) -> Result<Release, String> {
    if prereleases {
        newest(&get(&api.list, 4 << 20)?, true)
    } else {
        let answer = get(&api.latest, 1 << 20)?;
        let json: serde_json::Value = serde_json::from_slice(&answer).map_err(|e| format!("unreadable answer: {e}"))?;
        Release::from_json(&json)
    }
}

/// What `--update-check` says: the newest release and what the notice's Update button
/// would do for it here. Changes nothing.
pub fn describe(prereleases: bool) -> Result<String, String> {
    let release = check(&Api::github(), prereleases)?;
    let running = Version::running();
    let mut text = format!(
        "running {running}, newest {}{}\n",
        release.version,
        if release.prerelease { " (a pre-release)" } else { "" }
    );
    if release.version <= running {
        text.push_str("this is the newest: nothing to update\n");
        return Ok(text);
    }
    text.push_str(&format!("release page: {}\n", release.version.page()));
    let route = apply::route();
    match (&route, own_platform()) {
        (apply::Route::Script, _) => text.push_str(
            "Updating would run the release's install.sh (it downloads the package for this system, \
             checks it against SHA256SUMS and installs it with apt, dnf, pkg or into /usr/local), asking for the \
             password in a dialog where there is one, else showing the command for a terminal\n",
        ),
        (route, Some(platform)) => match release.package(platform) {
            Some(asset) => text.push_str(&format!(
                "Updating would download {} and check it against SHA256SUMS, then {}\n",
                asset.name,
                match route {
                    apply::Route::Manual(why) => format!("show it in the file manager ({why})"),
                    _ => "replace this program with it and restart, keeping the old one until the new has run".into(),
                }
            )),
            None => text.push_str(&format!("this release has no package for {platform}\n")),
        },
        (_, None) => text.push_str("there is no package for this system\n"),
    }
    if !release.notes.is_empty() {
        text.push_str(&format!("\nrelease notes:\n{}\n", release.notes));
    }
    Ok(text)
}

/// The most a package may be: a bad answer must not fill the disk.
const MAX_PACKAGE: u64 = 400 << 20;

/// The checksum a `SHA256SUMS` file gives a file.
pub fn listed_checksum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// Download the release's package for `platform` into `folder` and check it against the
/// release's `SHA256SUMS`. Nothing is left under the package's name unless it matches
/// (the old version stays whatever happens). `progress(done, total)` is called as it goes.
/// Returns where the package is. Blocks.
pub fn download(
    api: &Api,
    release: &Release,
    platform: &str,
    folder: &std::path::Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<std::path::PathBuf, String> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    let asset = release.package(platform).ok_or_else(|| format!("this release has no package for {platform}"))?;
    let sums = release.asset("SHA256SUMS").ok_or("this release has no SHA256SUMS: nothing was downloaded")?;
    for a in [asset, sums] {
        if !a.url.starts_with(&api.downloads) {
            return Err(format!("{} is not on the project's release page: nothing was downloaded", a.url));
        }
    }
    let sums = String::from_utf8(get(&sums.url, 1 << 20)?).map_err(|_| "SHA256SUMS is not text")?;
    let wanted = listed_checksum(&sums, &asset.name)
        .ok_or_else(|| format!("SHA256SUMS does not list {}: nothing was installed", asset.name))?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    // Nothing of an earlier release or a stopped download stays.
    apply::clean(folder, Some(&asset.name));
    let part = folder.join(format!("{}.part", asset.name));
    let target = folder.join(&asset.name);
    // A package fetched and checked before is kept; it is checked again.
    if let Ok(bytes) = std::fs::read(&target) {
        use sha2::{Digest, Sha256};
        let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if got == wanted {
            progress(bytes.len() as u64, bytes.len() as u64);
            return Ok(target);
        }
        let _ = std::fs::remove_file(&target);
    }
    let result = (|| {
        let mut response =
            agent().get(&asset.url).header("User-Agent", "ownoscope").call().map_err(|e| e.to_string())?;
        let total = response.body().content_length().unwrap_or(0);
        if total > MAX_PACKAGE {
            return Err("the package is larger than any release has been".to_string());
        }
        let mut body = response.body_mut().as_reader();
        let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        let (mut hash, mut done, mut buffer) = (Sha256::new(), 0u64, vec![0u8; 64 << 10]);
        loop {
            let n = body.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > MAX_PACKAGE {
                return Err("the package is larger than any release has been".into());
            }
            hash.update(&buffer[..n]);
            file.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
            progress(done, total);
        }
        file.flush().map_err(|e| e.to_string())?;
        if total != 0 && done != total {
            return Err("the download stopped before the end".into());
        }
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != wanted {
            return Err(format!("{} does not match its checksum in SHA256SUMS: it was thrown away", asset.name));
        }
        std::fs::rename(&part, &target).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result.map(|()| target)
}

/// The install script of the packages (`packaging/install.sh`) for a release: Linux and
/// FreeBSD installs go through it, so that the rules for what is installed how are in one
/// place. It checks its download against `SHA256SUMS` itself.
pub fn install_script(version: Version) -> String {
    include_str!("../packaging/install.sh").replacen("VERSION='@VERSION@'", &format!("VERSION='{version}'"), 1)
}

/// How an update is handed over on Linux and FreeBSD.
#[derive(Debug, PartialEq, Eq)]
pub enum Install {
    /// The script ran and finished; what it said.
    Done(String),
    /// It could not run without a terminal (no `pkexec`, or no desktop to ask the
    /// password on): the command to run in one.
    Terminal(String),
    /// It ran and failed; what it said. The old version stays.
    Failed(String),
}

/// Whether a window can ask for the password: `pkexec` and a desktop to show it on.
fn password_dialog() -> Option<&'static str> {
    let desktop = std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some();
    let found = std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("pkexec").is_file()));
    (cfg!(target_os = "linux") && desktop && found).then_some("pkexec")
}

/// Install `release` with its install script: write the script into `folder` and run it,
/// asking for the password in a dialog if the system has one. The script downloads the
/// package, checks it against `SHA256SUMS`, and leaves the old version where it is if
/// anything fails. Blocks (a minute or so).
pub fn install(version: Version, folder: &std::path::Path) -> Install {
    let script = folder.join("install.sh");
    if let Err(e) = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&script, install_script(version))) {
        return Install::Failed(format!("could not write {}: {e}", script.display()));
    }
    let Some(root) = password_dialog() else {
        return Install::Terminal(format!("sh '{}'", script.display()));
    };
    let output = std::process::Command::new("sh")
        .arg(&script)
        .env("OWNOSCOPE_ROOT", root)
        .stdin(std::process::Stdio::null())
        .output();
    // Nothing of the update stays in the data folder (the script is written again each time).
    let _ = std::fs::remove_file(&script);
    match output {
        Ok(o) => {
            let said = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            if o.status.success() { Install::Done(said) } else { Install::Failed(said) }
        }
        Err(e) => Install::Failed(format!("could not run sh: {e}")),
    }
}

/// Show a downloaded package (macOS, Windows) in the file manager, for the user to open.
pub fn reveal(path: &std::path::Path) -> Result<(), String> {
    let mut command = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(path);
        c
    } else if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("explorer");
        c.arg(format!("/select,{}", path.display()));
        c
    } else {
        return Err("not used on this system".into());
    };
    command.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn versions_compare_by_number() {
        let v = |t| Version::parse(t).unwrap();
        assert!(v("v0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert_eq!(v("v0.4.0"), v("0.4.0"));
        assert_eq!(v("v1.2.3").to_string(), "1.2.3");
        assert_eq!(v("1.2.3").page(), format!("{RELEASES}/tag/v1.2.3"));
        for bad in ["", "v1.2", "1.2.3.4", "1.2.x", "1.2.3-rc1", "vv1.2.3"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        Version::running();
    }

    #[test]
    fn the_answer_is_read() {
        let r = Release::from_json(&serde_json::from_str(r#"{"tag_name": "v0.5.0", "name": "x"}"#).unwrap()).unwrap();
        assert_eq!(r.version, Version([0, 5, 0]));
        assert!(!r.prerelease && r.assets.is_empty() && r.notes.is_empty());
        for bad in [r#"{"message": "rate limit"}"#, r#"{"tag_name": "nightly"}"#] {
            assert!(Release::from_json(&serde_json::from_str(bad).unwrap()).is_err());
        }
    }

    #[test]
    fn pre_releases_are_taken_only_when_asked_for() {
        let list = br#"[
            {"tag_name": "v0.7.1", "prerelease": true, "body": "polish needed"},
            {"tag_name": "v0.7.2", "prerelease": true, "draft": true},
            {"tag_name": "v0.7.0", "prerelease": false, "body": "stable"},
            {"tag_name": "v0.6.8", "prerelease": false}]"#;
        assert_eq!(newest(list, false).unwrap().version, Version([0, 7, 0]));
        let pre = newest(list, true).unwrap();
        assert_eq!((pre.version, pre.prerelease, pre.notes.as_str()), (Version([0, 7, 1]), true, "polish needed"));
        assert!(newest(b"[]", true).is_err());
        assert!(newest(b"{}", true).is_err());
    }

    #[test]
    fn a_checksum_is_found_by_the_files_name() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let sums = format!("{a}  ownoscope-1.0.0-linux-x86_64.deb\n{b} *ownoscope-1.0.0-macos-arm64.zip\nshort  x\n");
        assert_eq!(listed_checksum(&sums, "ownoscope-1.0.0-macos-arm64.zip"), Some(b));
        assert_eq!(listed_checksum(&sums, "ownoscope-1.0.0-linux-x86_64.deb"), Some(a));
        assert_eq!(listed_checksum(&sums, "x"), None);
        assert_eq!(listed_checksum(&sums, "missing"), None);
    }

    #[test]
    fn the_script_comes_with_its_version() {
        let script = install_script(Version([1, 2, 3]));
        assert!(script.contains("\nVERSION='1.2.3'\n"));
        assert!(!script.contains("VERSION='@VERSION@'"));
    }

    /// The script, as the program writes it, with a fake `sudo`-like root command and a
    /// release in a folder, installs nothing without a matching checksum and says why.
    #[cfg(unix)]
    #[test]
    fn the_script_stops_on_a_wrong_checksum() {
        let dir = folder("script");
        let release = dir.join("release");
        std::fs::create_dir_all(&release).unwrap();
        // Whatever kind this system takes, the file name is the one the script asks for.
        let say = std::process::Command::new("sh").arg("-c").arg("uname -s").output().unwrap();
        let system = String::from_utf8_lossy(&say.stdout).trim().to_string();
        if system != "Linux" {
            return;
        }
        // x86_64 or aarch64, as the packages are named.
        let package = format!("ownoscope-9.0.0-linux-{}.tar.gz", std::env::consts::ARCH);
        std::fs::write(release.join("SHA256SUMS"), format!("{}  {package}\n", "0".repeat(64))).unwrap();
        std::fs::write(release.join(&package), b"not a package").unwrap();
        std::fs::write(dir.join("install.sh"), install_script(Version([9, 0, 0]))).unwrap();
        let out = std::process::Command::new("sh")
            .arg(dir.join("install.sh"))
            .arg("--tar")
            .env("OWNOSCOPE_DOWNLOAD", &release)
            .env("OWNOSCOPE_ROOT", "echo")
            .output()
            .unwrap();
        assert!(!out.status.success());
        let text = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(text.contains("checksum") || text.contains("glibc") || text.contains("download"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A server that answers each path with a body, or with `cut` bytes of it and then
    /// nothing, and stops after `requests`.
    fn serve(files: Vec<(&'static str, Vec<u8>)>, cut: Option<usize>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut request = [0u8; 2048];
                let n = stream.read(&mut request).unwrap_or(0);
                let path = String::from_utf8_lossy(&request[..n]).split_whitespace().nth(1).unwrap_or("").to_string();
                match files.iter().find(|(p, _)| *p == path) {
                    Some((_, body)) => {
                        let _ = write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let sent = if path.ends_with(".zip") { cut.unwrap_or(body.len()) } else { body.len() };
                        let _ = stream.write_all(&body[..sent]);
                    }
                    None => {
                        let _ = stream
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    }
                }
            }
        });
        base
    }

    fn sum(data: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn release(base: &str, platform: &str) -> Release {
        let asset = |name: &str| Asset { name: name.into(), url: format!("{base}/download/{name}") };
        Release {
            version: Version([9, 0, 0]),
            prerelease: false,
            notes: String::new(),
            assets: vec![asset(&format!("ownoscope-9.0.0-{platform}.zip")), asset("SHA256SUMS")],
        }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("ownoscope-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn a_good_package_is_kept_and_a_bad_one_thrown_away() {
        let package: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let name = "ownoscope-9.0.0-macos-arm64.zip";
        let good = format!("{}  {name}\n", sum(&package));
        let wrong = format!("{}  {name}\n", sum(b"another file"));
        let unlisted = format!("{}  other.zip\n", sum(&package));
        for (case, sums, cut, ok) in [
            ("good", good.clone(), None, true),
            ("wrong checksum", wrong, None, false),
            ("not listed", unlisted, None, false),
            ("cut off", good, Some(1000), false),
        ] {
            let base = serve(
                vec![
                    ("/download/SHA256SUMS", sums.into_bytes()),
                    (&format!("/download/{name}").leak()[..], package.clone()),
                ],
                cut,
            );
            let dir = folder(&case.replace(' ', "-"));
            let mut last = 0;
            let result =
                download(&Api::local(&base), &release(&base, "macos-arm64"), "macos-arm64", &dir, &mut |done, _| {
                    last = done
                });
            assert_eq!(result.is_ok(), ok, "{case}: {result:?}");
            match result {
                Ok(path) => {
                    assert_eq!(std::fs::read(path).unwrap(), package);
                    assert_eq!(last, package.len() as u64);
                }
                Err(_) => {
                    assert_eq!(std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0), 0, "{case}: nothing is left")
                }
            }
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_kept_package_is_not_fetched_again_and_old_files_go() {
        let package: Vec<u8> = (0..5000u32).map(|i| (i % 7) as u8).collect();
        let name = "ownoscope-9.0.0-macos-arm64.zip";
        let sums = format!("{}  {name}\n", sum(&package));
        let base = serve(vec![("/download/SHA256SUMS", sums.into_bytes())], None);
        let dir = folder("kept");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), &package).unwrap();
        std::fs::write(dir.join("ownoscope-8.0.0-macos-arm64.zip"), b"older").unwrap();
        std::fs::write(dir.join("half.zip.part"), b"half").unwrap();
        // The server has no package: only the kept file can satisfy this.
        let path =
            download(&Api::local(&base), &release(&base, "macos-arm64"), "macos-arm64", &dir, &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), package);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "only the package is left");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_package_from_elsewhere_is_not_fetched() {
        let base = serve(vec![], None);
        let mut r = release(&base, "macos-arm64");
        r.assets[0].url = "http://127.0.0.1:1/ownoscope.zip".into();
        let dir = folder("elsewhere");
        let e = download(&Api::local(&base), &r, "macos-arm64", &dir, &mut |_, _| {}).unwrap_err();
        assert!(e.contains("not on the project's release page"), "{e}");
        let e = download(&Api::local(&base), &r, "windows-x86_64", &dir, &mut |_, _| {}).unwrap_err();
        assert!(e.contains("no package for windows-x86_64"), "{e}");
        assert!(!dir.exists());
    }

    /// Needs the network: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn github_names_a_latest_release() {
        check(&Api::github(), false).unwrap();
        check(&Api::github(), true).unwrap();
    }
}
