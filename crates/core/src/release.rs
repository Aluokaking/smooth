//! New versions: what GitHub says about the newest one, and what is remembered from one run to the next.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// Where releases come from.
const REPO: &str = "Aluokaking/smooth";
pub fn latest_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}
/// The file of a release that is the program, for this processor. Older copies know the first name only.
const FILE: &str = if cfg!(target_arch = "aarch64") { "smooth-arm64.exe" } else { "smooth.exe" };
/// Nothing this program has a reason to be bigger than.
pub const LARGEST: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32, pub u32);
impl Version {
    /// The fourth number orders fork builds. Zero is reserved for plain
    /// versions in a pre-fork update.json, never accepted as a release.
    pub fn parse(s: &str) -> Option<Version> {
        let number = |p: &str| p.parse::<u32>().ok().filter(|n| n.to_string() == p);
        let s = s.trim();
        let s = s.strip_prefix('v').unwrap_or(s);
        let (base, revision) = match s.split_once("-liquid-glass.") {
            Some((base, build)) => (base, number(build).filter(|&n| n != 0)?),
            None => (s, 0),
        };
        let mut n = base.split('.').map(number);
        let v = Version(n.next()??, n.next()??, n.next()??, revision);
        n.next().is_none().then_some(v)
    }
    /// The one that is running.
    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
    }
}
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)?;
        if self.3 > 0 {
            write!(f, "-liquid-glass.{}", self.3)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Head(String),
    Item(String),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    pub notes: Vec<Note>,
    pub page: String,
    /// ZIP releases can only be opened in the browser.
    pub program: Option<Program>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub url: String,
    pub size: u64,
    /// SHA-256 in small hexadecimal letters.
    pub sum: String,
}

/// Only accept the canonical fork page, tag and asset URL together. A ZIP is
/// never an executable, even if GitHub supplies a digest for it.
pub fn read(json: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(json).ok()?;
    if v["draft"] != false || v["prerelease"] != false {
        return None;
    }
    let tag = v["tag_name"].as_str()?;
    let version = Version::parse(tag)?;
    let page = format!("https://github.com/{REPO}/releases/tag/{tag}");
    if version.3 == 0 || tag != format!("v{version}") || v["html_url"] != page {
        return None;
    }
    let assets = v["assets"].as_array()?;
    let download = format!("https://github.com/{REPO}/releases/download/{tag}/");
    let program = assets.iter().find_map(|a| {
        let url = format!("{download}{FILE}");
        if a["name"] != FILE || a["browser_download_url"] != url {
            return None;
        }
        let size = a["size"].as_u64()?;
        let digest = a["digest"].as_str()?.to_ascii_lowercase();
        let sum = digest.strip_prefix("sha256:")?;
        ((1..=LARGEST).contains(&size) && sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Program { url, size, sum: sum.into() })
    });
    if program.is_none()
        && !assets.iter().any(|a| {
            let Some(name) = a["name"].as_str() else { return false };
            let lower = name.to_ascii_lowercase();
            lower.starts_with("smooth")
                && lower.ends_with(".zip")
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                && a["browser_download_url"] == format!("{download}{name}")
                && a["size"].as_u64().is_some_and(|n| n > 0)
        })
    {
        return None;
    }
    Some(Release { version, notes: notes(v["body"].as_str().unwrap_or_default()), page, program })
}

/// The Markdown of a release as plain lines.
fn notes(md: &str) -> Vec<Note> {
    let mut v: Vec<Note> = vec![];
    // Whether the next line still belongs to the last one.
    let mut on = false;
    for l in md.lines().map(str::trim) {
        if l.is_empty() || l.starts_with("<!--") {
            on = false;
        } else if l.starts_with('#') {
            v.push(Note::Head(plain(l.trim_start_matches('#'))));
            on = false;
        } else if let Some(t) = l.strip_prefix("- ").or(l.strip_prefix("* ")) {
            v.push(Note::Item(plain(t)));
            on = true;
        } else if let (true, Some(Note::Item(t) | Note::Text(t))) = (on, v.last_mut()) {
            *t = format!("{t} {}", plain(l));
        } else {
            v.push(Note::Text(plain(l)));
            on = true;
        }
    }
    v.retain(|n| !matches!(n, Note::Head(t) | Note::Item(t) | Note::Text(t) if t.is_empty()));
    v.truncate(60);
    v
}
/// Without the signs that make words bold, and with links reduced to their words.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('[') {
        let Some((b, c)) = rest[a..].find("](").and_then(|b| Some((a + b, a + b + rest[a + b..].find(')')?))) else { break };
        out += &rest[..a];
        out += &rest[a + 1..b];
        rest = &rest[c + 1..];
    }
    out += rest;
    out.replace("**", "").replace('`', "").trim().chars().take(400).collect()
}

/// Kept in `update.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// The version that ran last.
    pub ran: String,
    /// The newest one the user was told about.
    pub told: String,
    /// One that did not start and was taken back.
    pub failed: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Updated,
    Failed(String),
}
impl Memory {
    /// Called once at every start: is there something to say about the version now running?
    pub fn begin(&mut self, own: Version) -> Option<News> {
        let was = Version::parse(&std::mem::replace(&mut self.ran, own.to_string()));
        match std::mem::take(&mut self.failed) {
            f if !f.is_empty() => Some(News::Failed(f)),
            _ => was.filter(|w| *w < own).map(|_| News::Updated),
        }
    }
    /// Whether this version is still news. It is only once.
    pub fn tell(&mut self, v: Version) -> bool {
        let new = Version::parse(&self.told).is_none_or(|t| t < v);
        if new {
            self.told = v.to_string();
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(change: impl Fn(&mut Value)) -> Option<Release> {
        let mut v = serde_json::json!({
            "tag_name": "v0.7.1-liquid-glass.2", "draft": false, "prerelease": false, "html_url": "https://github.com/Aluokaking/smooth/releases/tag/v0.7.1-liquid-glass.2",
            "body": "## New\r\n\r\n- **Updates** from the [program](https://x.y/z) itself,\r\n  with `notes`\r\n* Second\r\n\r\nThanks!\r\n",
            "assets": [{
                "name": FILE, "size": 3000000, "digest": "sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
                "url": "https://api.github.com/repos/Aluokaking/smooth/releases/assets/1",
                "browser_download_url": format!("https://github.com/Aluokaking/smooth/releases/download/v0.7.1-liquid-glass.2/{FILE}"),
            }],
        });
        change(&mut v);
        read(&v.to_string())
    }

    /// The program for the other kind of processor.
    const OTHER: &str = if cfg!(target_arch = "aarch64") { "smooth.exe" } else { "smooth-arm64.exe" };

    #[test]
    fn fork_channel_and_numeric_revisions() {
        assert_eq!(latest_url(), "https://api.github.com/repos/Aluokaking/smooth/releases/latest");
        let version = |s| Version::parse(s).unwrap();
        assert!(version("v0.7.1-liquid-glass.1") < version("v0.7.1-liquid-glass.2"));
        assert!(version("0.7.1-liquid-glass.2") < version("0.7.1-liquid-glass.10"));
        assert!(version("0.7.1-liquid-glass.10") < version("0.7.2-liquid-glass.1"));
        for bad in ["v0.7.1-liquid-glass.0", "v0.7.1-liquid-glass.01", "v0.7.1-liquid-glass.1.exe", "vv0.7.1", "0.7.1-beta.1"] {
            assert_eq!(Version::parse(bad), None);
        }
        assert!(Version::own().3 > 0);
    }
    #[test]
    fn versions() {
        let v = |s| Version::parse(s);
        assert_eq!(v("v0.2.10"), Some(Version(0, 2, 10, 0)));
        assert!(v("0.2.10") > v("0.2.9") && v("1.0.0") > v("0.99.99"));
        for bad in ["", "v", "1.2", "1.2.3.4", "0.3.0-beta", "1.+2.3", "1.2.99999999999"] {
            assert_eq!(v(bad), None, "{bad}");
        }
        assert_eq!(Version::own().to_string(), env!("CARGO_PKG_VERSION"));
    }
    #[test]
    fn a_release() {
        let r = answer(|_| {}).unwrap();
        assert_eq!((r.version, r.program.as_ref().unwrap().size), (Version(0, 7, 1, 2), 3_000_000));
        assert!(r.program.unwrap().sum.starts_with("ba7816bf"));
        assert_eq!(r.notes, [Note::Head("New".into()), Note::Item("Updates from the program itself, with notes".into()), Note::Item("Second".into()), Note::Text("Thanks!".into())]);
    }
    #[test]
    fn each_processor_gets_its_own_file() {
        let r = answer(|v| {
            let mut other = v["assets"][0].clone();
            (other["name"], other["size"]) = (OTHER.into(), 1.into());
            v["assets"].as_array_mut().unwrap().insert(0, other);
        });
        assert_eq!(r.unwrap().program.unwrap().size, 3_000_000);
    }
    /// Whatever cannot be checked, or comes from somewhere else, is not offered.
    #[test]
    fn not_a_release() {
        assert_eq!(answer(|v| v["draft"] = true.into()), None);
        assert_eq!(answer(|v| v["html_url"] = "https://github.com/fursonek/smooth/releases/tag/v0.7.1-liquid-glass.2".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = format!("https://github.com/fursonek/smooth/releases/download/v0.7.1-liquid-glass.2/{FILE}").into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = format!("https://github.com/Aluokaking/smooth/releases/download/v0.7.1-liquid-glass.1/{FILE}").into()), None);
        assert_eq!(
            answer(|v| {
                v["tag_name"] = "v1.0.0".into();
                v["html_url"] = "https://github.com/Aluokaking/smooth/releases/tag/v1.0.0".into();
                v["assets"][0]["browser_download_url"] = format!("https://github.com/Aluokaking/smooth/releases/download/v1.0.0/{FILE}").into();
            }),
            None
        );
        assert_eq!(answer(|v| v["prerelease"] = true.into()), None);
        assert_eq!(answer(|v| v["assets"][0]["name"] = OTHER.into()), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = Value::Null), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = "sha256:12".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["size"] = (1u64 << 40).into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "https://github.com/Aluokaking/smooth-shell/releases/download/v0.7.1-liquid-glass.2/smooth.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "http://github.com/Aluokaking/smooth/releases/download/v0.7.1-liquid-glass.2/smooth.exe".into()), None);
        assert_eq!(read(r#"{"message": "Not Found"}"#), None);
    }
    #[test]
    fn zip_only_is_manual_and_a_verified_program_wins_in_either_order() {
        let name = "Smooth-0.7.1-liquid-glass-spotlight-win64.zip";
        let zip = serde_json::json!({"name": name, "size": 1440000,
            "browser_download_url": format!("https://github.com/Aluokaking/smooth/releases/download/v0.7.1-liquid-glass.2/{name}")});
        let manual = answer(|v| v["assets"][0] = zip.clone()).unwrap();
        assert_eq!(manual.program, None);
        assert_eq!(manual.page, "https://github.com/Aluokaking/smooth/releases/tag/v0.7.1-liquid-glass.2");
        assert!(answer(|v| {
            v["assets"][0] = zip.clone();
            v["assets"][0]["browser_download_url"] = "https://github.com/fursonek/smooth/releases/download/v0.7.1/smooth.zip".into();
        })
        .is_none());
        for at in [0, 1] {
            assert!(answer(|v| v["assets"].as_array_mut().unwrap().insert(at, zip.clone())).unwrap().program.is_some());
        }
    }
    #[test]
    fn told_once() {
        let mut m = Memory::default();
        assert!(m.tell(Version(0, 3, 0, 0)) && !m.tell(Version(0, 3, 0, 0)) && !m.tell(Version(0, 2, 9, 0)) && m.tell(Version(0, 3, 1, 0)));
    }
    #[test]
    fn after_an_update() {
        let mut m = Memory::default();
        // The very first start is no update.
        assert_eq!(m.begin(Version(0, 2, 0, 0)), None);
        assert_eq!(m.begin(Version(0, 3, 0, 0)), Some(News::Updated));
        assert_eq!(m.begin(Version(0, 3, 0, 0)), None);
        // Back to an old one by hand.
        assert_eq!(m.begin(Version(0, 2, 0, 0)), None);
        m.failed = "0.3.1".into();
        assert_eq!(m.begin(Version(0, 2, 0, 0)), Some(News::Failed("0.3.1".into())));
        assert_eq!(m.begin(Version(0, 2, 0, 0)), None);
    }
}
