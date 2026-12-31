//! What typing in Start finds.
use crate::state::*;
use crate::ui::g;
use smooth_core::i18n::{pair, tr};
use smooth_core::removal::Remove;
use smooth_core::{calc, quickadd, search};
use smooth_platform::apps::App;
use std::collections::HashSet;

/// Pages of Windows settings and tools people look for: the name, what they might type instead, separated by commas, and
/// what to open. Without a colon in it that is a file in the folder of the system.
const PAGES: &[(&str, &str, &str, char)] = &[
    ("Display", "screen resolution, scaling, refresh rate", "ms-settings:display", g::SCREEN),
    ("Sound", "speakers, microphone, headphones", "ms-settings:sound", g::SPEAKER),
    ("Volume mixer", "", "ms-settings:apps-volume", g::SPEAKER),
    ("Bluetooth and devices", "", "ms-settings:bluetooth", g::BLUETOOTH),
    ("Wi-Fi", "", "ms-settings:network-wifi", g::WIFI[4]),
    ("Network and internet", "Ethernet, proxy, IP address", "ms-settings:network", g::NETWORK),
    ("VPN", "", "ms-settings:network-vpn", g::SHIELD),
    ("Wallpaper", "desktop background", "ms-settings:personalization-background", g::PICTURE),
    ("Colours", "dark mode, light mode, accent color", "ms-settings:personalization-colors", g::BRUSH),
    ("Lock screen", "", "ms-settings:lockscreen", g::LOCK),
    ("Fonts", "", "ms-settings:fonts", g::TEXT),
    ("Installed apps", "uninstall a program, add or remove programs", "ms-settings:appsfeatures", g::APPS),
    ("Default apps", "default browser, file types", "ms-settings:defaultapps", g::APPS),
    ("Startup apps", "", "ms-settings:startupapps", g::APPS),
    ("Optional features", "", "ms-settings:optionalfeatures", g::ADD),
    ("Windows Update", "check for updates", "ms-settings:windowsupdate", g::RESTART),
    ("Recovery", "reset this PC, advanced startup", "ms-settings:recovery", g::RESTART),
    ("Power and sleep", "battery, screen timeout", "ms-settings:powersleep", g::POWER),
    ("Storage", "free up space, temporary files", "ms-settings:storagesense", g::DISK),
    ("Mouse", "", "ms-settings:mousetouchpad", g::SETTINGS),
    ("Touchpad", "", "ms-settings:devices-touchpad", g::SETTINGS),
    ("Keyboard", "on-screen keyboard, sticky keys", "ms-settings:easeofaccess-keyboard", g::KEYBOARD),
    ("Language and region", "add a language, keyboard layout", "ms-settings:regionlanguage", g::GLOBE),
    ("Date and time", "time zone", "ms-settings:dateandtime", g::CLOCK),
    ("Printers and scanners", "", "ms-settings:printers", g::FILE),
    ("Accounts", "", "ms-settings:yourinfo", g::PERSON),
    ("Sign-in options", "password, PIN, fingerprint", "ms-settings:signinoptions", g::KEY),
    ("Privacy and security", "camera, location, permissions", "ms-settings:privacy", g::SHIELD),
    ("Windows Security", "antivirus, firewall, virus scan", "windowsdefender:", g::SHIELD),
    ("Device encryption", "BitLocker", "ms-settings:deviceencryption", g::LOCK),
    ("Notifications", "do not disturb", "ms-settings:notifications", g::BELL),
    ("Accessibility", "text size, magnifier, animation effects, contrast", "ms-settings:easeofaccess", g::ACCESS),
    ("Night light", "", "ms-settings:nightlight", g::NIGHT),
    ("Taskbar", "", "ms-settings:taskbar", g::APPS),
    ("About this PC", "computer name, Windows version, system information", "ms-settings:about", g::INFO),
    ("Device Manager", "drivers", "devmgmt.msc", g::CPU),
    ("Computer Management", "", "compmgmt.msc", g::SCREEN),
    ("Disk Management", "partitions, drive letters", "diskmgmt.msc", g::DISK),
    ("Services", "", "services.msc", g::SETTINGS),
    ("Windows features", "turn Windows features on or off", "OptionalFeatures.exe", g::ADD),
    ("Event Viewer", "", "eventvwr.msc", g::TODO),
    ("Task Scheduler", "", "taskschd.msc", g::TIMER),
    ("Advanced system settings", "environment variables, virtual memory", "SystemPropertiesAdvanced.exe", g::SETTINGS),
    ("Create a restore point", "System Restore", "SystemPropertiesProtection.exe", g::RESTART),
    ("Control Panel", "", "control.exe", g::SETTINGS),
    ("Network connections", "", "shell:::{7007ACC7-3202-11D1-AAD2-00805FC1270E}", g::NETWORK),
    ("Power options", "power plan", "shell:::{025A5937-A6BE-4686-A844-36FE4BEC8B6D}", g::BOLT),
    ("Credential Manager", "saved passwords", "shell:::{1206F5F1-0569-412C-8FEC-3204630DFB70}", g::KEY),
];

/// One of them by its name, if this Windows has it.
pub fn tool(name: &str) -> Option<(char, &'static str, Act)> {
    let (name, _, to, glyph) = PAGES.iter().find(|p| p.0 == name)?;
    let to = if to.contains(':') { to.to_string() } else { Some(smooth_platform::util::system(to)).filter(|p| std::path::Path::new(p).exists())? };
    Some((*glyph, tr(name), Act::Url(to)))
}

fn hit(title: &str, sub: &str, icon: IconRef, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.into(), sub: sub.into(), icon, act, kind, score }
}

/// The AppsFolder display language can differ from the shell's language.
/// Keep the original launch ID, icon and actions even for translated queries.
fn chinese_name(id: &str) -> Option<&'static str> {
    if id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
        Some("文件资源管理器")
    } else if id.eq_ignore_ascii_case("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App") {
        Some("计算器")
    } else if id.eq_ignore_ascii_case("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel") {
        Some("设置")
    } else {
        None
    }
}

struct IndexedApp {
    key: search::AppKey,
    translated: Option<(&'static str, search::AppKey)>,
    auxiliary: bool,
    name: String,
    target: String,
}

/// Invalidate the index even on in-place changes (uninstall, preview data).
#[derive(Default)]
pub struct Catalog {
    apps: Vec<App>,
    index: std::cell::OnceCell<Vec<IndexedApp>>,
}
impl std::ops::Deref for Catalog {
    type Target = Vec<App>;
    fn deref(&self) -> &Self::Target {
        &self.apps
    }
}
impl std::ops::DerefMut for Catalog {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.index.take();
        &mut self.apps
    }
}
impl From<Vec<App>> for Catalog {
    fn from(apps: Vec<App>) -> Self {
        let catalog = Self { apps, index: Default::default() };
        catalog.index();
        catalog
    }
}
impl FromIterator<App> for Catalog {
    fn from_iter<I: IntoIterator<Item = App>>(iter: I) -> Self {
        Vec::from_iter(iter).into()
    }
}
impl Catalog {
    fn index(&self) -> &[IndexedApp] {
        self.index.get_or_init(|| {
            self.apps
                .iter()
                .map(|a| {
                    let target = if a.shared { "" } else { &a.target };
                    IndexedApp {
                        key: search::AppKey::new(&a.name, target, &a.id),
                        translated: chinese_name(&a.id).filter(|&n| n != a.name).map(|n| (n, search::AppKey::new(n, "", ""))),
                        auxiliary: auxiliary(&a.name, &a.target),
                        name: a.name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase(),
                        target: target.trim().trim_matches('"').replace('/', "\\").to_lowercase(),
                    }
                })
                .collect()
        })
    }
}

fn app_hit(app: &App, title: &str, score: i32) -> Hit {
    let id = app.id.as_str();
    let game = id.starts_with("steam:");
    hit(title, "", IconRef::App(id.into()), if game { tr("Game") } else { tr("App") }, Act::Launch(id.into()), score)
}
/// Where the program of an app is.
pub fn place(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    app_place(id, st.app(st.profile(id).map_or(id, |p| &p.app)))
}
fn app_place(id: &str, a: Option<&App>) -> Option<(char, &'static str, Act)> {
    let act = match a {
        // A pinned program goes by its path.
        None if id.contains(":\\") => Act::Reveal(id.into()),
        Some(a) if a.target.contains(":\\") => Act::Reveal(a.target.clone()),
        Some(a) if !a.place.is_empty() => Act::Url(a.place.clone()),
        _ => return None,
    };
    Some((g::FOLDER, tr("Open file location"), act))
}
/// What else can be done with an app: to run it, to have it at hand, to be rid of it.
pub fn with_app(st: &State, id: &str) -> [Vec<(char, &'static str, Act)>; 3] {
    app_actions(st, id, st.app(id))
}
fn app_actions(st: &State, id: &str, app: Option<&App>) -> [Vec<(char, &'static str, Act)>; 3] {
    let mut run = vec![];
    if !id.starts_with("steam:") {
        run.push((g::SHIELD, tr("Run as administrator"), Act::Admin(id.into())));
    }
    run.extend(app_place(id, app));
    if let Some((family, _)) = id.split_once('!') {
        run.push((g::SETTINGS, tr("App settings"), Act::Url(format!("ms-settings:appsfeatures-app?{family}"))));
    }
    let mut v = vec![];
    let pinned = st.pins().iter().any(|p| p == id);
    let start = st.cfg.bar.start_pins.as_ref().map_or(pinned, |pins| pins.contains(id));
    // One that is hidden from the bar is not there, pinned or not.
    let bar = pinned && !st.cfg.bar.hidden_apps.iter().any(|h| h == id);
    v.push(if start { (g::UNPIN, tr("Unpin from Start"), Act::StartPin(id.into(), false)) } else { (g::PIN, tr("Pin to Start"), Act::StartPin(id.into(), true)) });
    v.push(if bar { (g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())) } else { (g::PIN, tr("Pin to the bar"), Act::Pin(id.into())) });
    let gone = match app.map_or(&Remove::No, |a| &a.remove) {
        Remove::No => vec![],
        // Steam asks by itself, and the list of Windows has a button of its own.
        Remove::Steam(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Uninstall(id.into()))],
        Remove::List => vec![(g::DELETE, tr("Uninstall…"), Act::Url("ms-settings:appsfeatures".into()))],
        Remove::Package(_) | Remove::Entry(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Open(What::Menu(Menu::Uninstall(id.into()))))],
    };
    [run, v, gone]
}
impl Hit {
    pub fn key(&self) -> ResultKey {
        match (&self.act, &self.icon) {
            (Act::Launch(id), _) => ResultKey::App(id.clone()),
            (_, IconRef::File(p)) => ResultKey::File(p.to_lowercase()),
            (Act::Window(hwnd), _) => ResultKey::Window(*hwnd),
            (Act::Copy(value), _) => ResultKey::Value(value.clone()),
            (Act::Url(url), _) => ResultKey::Url(url.clone()),
            _ => ResultKey::Command(self.title.clone()),
        }
    }
    pub fn primary(&self) -> &'static str {
        if matches!(self.act, Act::Copy(_)) {
            tr("Copy result")
        } else {
            tr("Open")
        }
    }
    pub fn actions(&self, st: &State) -> Vec<(char, &'static str, Act)> {
        match (&self.act, &self.icon) {
            (Act::Launch(id), _) => with_app(st, id).concat(),
            (_, IconRef::File(p)) => vec![(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone())), (g::COPY, tr("Copy the path"), Act::Copy(p.clone()))],
            _ => vec![],
        }
    }
}
impl ResultKey {
    pub fn position(&self, hits: &[Hit]) -> Option<usize> {
        hits.iter().position(|h| match (self, &h.act, &h.icon) {
            (Self::App(key), Act::Launch(id), _) => key == id,
            (Self::File(key), _, IconRef::File(path)) => key.eq_ignore_ascii_case(path) || *key == path.to_lowercase(),
            (Self::Window(key), Act::Window(hwnd), _) => key == hwnd,
            (Self::Value(key), Act::Copy(value), _) => key == value,
            (Self::Url(key), Act::Url(url), _) => key == url && !matches!(&h.icon, IconRef::File(_)),
            (Self::Command(_), _, _) => h.key() == *self,
            _ => false,
        })
    }
    pub fn hit<'a>(&self, st: &'a State) -> Option<&'a Hit> {
        self.position(&st.results).map(|i| &st.results[i])
    }
}
pub fn replace(st: &mut State, results: Vec<Hit>, selected: Option<ResultKey>) {
    st.selected = selected.and_then(|k| k.position(&results)).unwrap_or(0);
    st.results = results;
}
pub fn file_hit(f: &smooth_platform::files::Hit) -> Hit {
    let dir = std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    hit(&f.name, &dir, IconRef::File(f.path.clone()), if f.folder { tr("Folder") } else { tr("File") }, Act::Url(f.path.clone()), 60)
}

/// Suppress installer utilities and documentation in search only. Keep the full
/// app catalogue for existing pins, task grouping, icon lookup and uninstall.
fn auxiliary(name: &str, target: &str) -> bool {
    let name = name.trim().to_lowercase();
    let exe = target.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    let tools = ["uninstall", "uninstaller", "readme", "manual", "documentation", "help", "diagnostic", "diagnostics", "repair"];
    name.split(|c: char| !c.is_alphanumeric()).any(|word| tools.contains(&word))
        || ["odbc data sources", "add a new tap", "application verifier", "memory diagnostic", "read me"].iter().any(|s| name.starts_with(s))
        || ["卸载", "使用手册", "帮助文档", "诊断工具", "修复工具", "自述文件"].iter().any(|s| name.contains(s))
        || smooth_platform::apps::installer(std::path::Path::new(&exe))
        || matches!(exe.as_str(), "odbcad32.exe" | "appverif.exe" | "mdsched.exe")
}

/// Give recent matches a head start while the Windows index answers.
fn recent(st: &State, q: &str, v: &mut Vec<Hit>) {
    if st.cfg.search.recent && q.chars().count() >= 2 {
        for (name, path) in &st.recent {
            if search::score(q, name).is_some_and(|s| s >= 250) {
                v.push(file_hit(&smooth_platform::files::Hit { name: name.clone(), path: path.clone(), folder: false }));
            }
        }
    }
}

pub fn files(st: &mut State, q: &str, indexed: &[smooth_platform::files::Hit]) {
    let selected = st.results.get(st.selected).map(Hit::key);
    let mut results = std::mem::take(&mut st.results);
    results.retain(|h| !matches!(h.icon, IconRef::File(_)));
    recent(st, q, &mut results);
    results.extend(indexed.iter().map(file_hit));
    sort(&mut results);
    replace(st, results, selected);
}

/// Everything that can be answered at once. Files arrive later, from `file_hit`.
pub fn results(st: &State, query: &str) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    let mut v = vec![];
    let comma = smooth_platform::util::decimal_comma();
    // `2027-02-01 - 2026-12-24` would also be a calculation.
    let days = quickadd::sum(q, smooth_core::date::Date::of(st.now));
    if let Some(sum) = days {
        let (title, sub, copy) = match sum {
            quickadd::Sum::Day(d) => (smooth_core::i18n::capital(&st.long_date(d)), d.key(), d.key()),
            quickadd::Sum::Days(n) => (smooth_core::i18n::plural(n, "day", "days"), q.to_string(), n.to_string()),
        };
        v.push(hit(&title, &sub, IconRef::Glyph(g::CALENDAR), tr("Result"), Act::Copy(copy), 1000));
    } else if let Some((x, unit)) = calc::convert(q, comma, smooth_platform::util::thousand_points()) {
        let value = calc::show(x, comma);
        v.push(hit(&format!("{value} {unit}"), q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(value), 1000));
    } else if let Some(x) = calc::eval(q, comma, smooth_platform::util::thousand_points()) {
        let s = calc::show(x, comma);
        v.push(hit(&s, q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(s.replace(' ', "")), 1000));
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if let Some(s) = quickadd::timer(q) {
        v.push(hit(&format!("{} {}", tr("Timer"), smooth_core::i18n::exact(s)), "", IconRef::Glyph(g::TIMER), tr("Command"), Act::Timer(s), 990));
    }
    if let Some((name, url)) = search::shortcut(q) {
        v.push(hit(&pair(name, words[1..].join(" ")), "", IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 950));
    }
    let other = search::other_layout(q);
    // Typed in the other layout by mistake. What was typed right comes first.
    let mistaken = |name: &str| other.as_deref().filter(|o| o.is_ascii() || !name.is_ascii()).and_then(|o| search::score_exact(o, name)).map(|s| s - 90);
    let score = |name: &str| search::score(q, name).max(mistaken(name));
    let habits = st.habits.lifts(q);
    let habit = |what: &str| habits.get(what).copied().unwrap_or(0);
    let query = search::AppQuery::new(q, other.as_deref());
    let pinyin = search::pinyin(q);
    let mut matches = Vec::new();
    let mut pinyin_app = false;
    for (a, entry) in st.apps.iter().zip(st.apps.index()) {
        if entry.auxiliary && !a.name.eq_ignore_ascii_case(q) {
            continue;
        }
        let translated = entry.translated.as_ref().and_then(|(_, key)| query.exact(key));
        let phonetic = query.phonetic(&entry.key);
        let literal = query.literal(&entry.key, &a.id).max((!a.shared).then(|| search::program_score(q, &a.target)).flatten());
        let (title, name) = match &entry.translated {
            Some((title, _)) if translated > literal.max(phonetic) => (*title, *title),
            _ => (a.name.as_str(), entry.name.as_str()),
        };
        if let Some(mut s) = literal.max(phonetic).max(translated) {
            let known = st.tasks.iter().any(|t| t.id == a.id) as i32 * 25;
            pinyin_app |= phonetic.is_some();
            let lift = habit(&a.id);
            // An explicit choice of a phonetic match competes with a product
            // alias on the next identical query, even for two initials.
            if phonetic.is_some() && lift >= 170 {
                s = s.max(770)
            }
            matches.push((a, title, s + known + lift, name, entry.target.as_str()));
        }
    }
    // Prefer the stable, registered AppsFolder ID to a versioned path alias.
    matches.sort_by_key(|(a, _, rank, ..)| (std::cmp::Reverse(*rank), a.id.starts_with('{'), a.target.is_empty(), a.name.len(), a.id.len()));
    let (mut names, mut targets) = (HashSet::new(), HashSet::new());
    for (a, title, rank, name, target) in matches {
        if names.contains(name) || !target.is_empty() && targets.contains(target) {
            continue;
        }
        names.insert(name);
        targets.insert(target);
        v.push(app_hit(a, title, rank));
    }
    recent(st, q, &mut v);
    let commands: [(&'static str, char, Act); 18] = [
        ("Settings", g::SETTINGS, Act::Open(What::Settings(Page::General))),
        ("Lock", g::LOCK, Act::Session(Session::Lock)),
        ("Sleep", g::MOON, Act::Session(Session::Sleep)),
        ("Hibernate", g::HIBERNATE, Act::Session(Session::Hibernate)),
        ("Restart", g::RESTART, Act::Session(Session::Restart)),
        ("Shut down", g::POWER, Act::Session(Session::ShutDown)),
        ("Sign out", g::SIGN_OUT, Act::Session(Session::SignOut)),
        ("Focus", g::FOCUS, Act::Focus),
        ("Stopwatch", g::TIMER, Act::Stopwatch),
        ("Quick settings", g::SETTINGS, Act::Open(What::Quick(Quick::Main))),
        ("Screenshot", g::PICTURE, Act::Url("ms-screenclip:".into())),
        ("Clipboard", g::STASH, Act::Open(What::Clips)),
        ("Colour picker", g::PICKER, Act::ColorPicker),
        ("Task Manager", g::SPEED, Act::Url(smooth_platform::util::system("taskmgr.exe"))),
        ("Run", g::WINDOW, Act::RunDialog),
        ("Show desktop", g::HIDE, Act::ShowDesktop),
        ("Calendar", g::CALENDAR, Act::Open(What::Calendar)),
        ("Weather", g::SUN, Act::Open(What::Weather)),
    ];
    for (name, glyph, act) in commands {
        if name == "Weather" && st.weather.is_none() || name == "Hibernate" && !st.can_hibernate || name == "Sleep" && !st.can_sleep {
            continue;
        }
        // Nobody wants the computer to restart because of a slip in "reset".
        let found = |name: &str| if matches!(act, Act::Session(_)) { search::score_exact(q, name) } else { score(name).max(pinyin(name)) };
        if let Some(s) = found(tr(name)).max(found(name)) {
            v.push(hit(tr(name), smooth_core::APP, IconRef::Glyph(glyph), tr("Command"), act, s - 30));
        }
    }
    // "Windows recovery" is the page "Recovery", while "Windows Update" has it in its name.
    let bare = q.get(..8).filter(|w| w.eq_ignore_ascii_case("windows ")).map(|w| q[w.len()..].trim_start());
    for (name, also, url, glyph) in PAGES {
        let tool = !url.contains(':');
        let found = |q: &str| {
            // Exactly, and more than letters here and there: there are many of them.
            let enough = 230 * q.split_whitespace().count() as i32;
            let called = [*also, tr(also)].into_iter().flat_map(|w| w.split(", ")).filter_map(|w| search::score_exact(q, w)).max().filter(|s| *s > enough);
            let file = tool.then(|| search::program_score(q, url)).flatten();
            search::score(q, tr(name)).max(search::score(q, name)).max(called.map(|s| s - 25)).max(file)
        };
        let Some(mut s) = found(q).max(bare.and_then(found)).max(mistaken(tr(name))).max(mistaken(name)).max(pinyin(tr(name))) else { continue };
        // A short abbreviation such as "bl" should launch the app before
        // suggesting the Bluetooth settings page. Keep exact tool names.
        if pinyin_app && q.len() == 2 && !tool && s < 1000 {
            s = s.min(350);
        }
        // Windows has some of its tools among its apps.
        if tool && st.apps.iter().any(|a| a.target.rsplit('\\').next().is_some_and(|f| f.eq_ignore_ascii_case(url))) {
            continue;
        }
        let (sub, kind, to) = if tool { (*url, tr("App"), smooth_platform::util::system(url)) } else { (tr("Windows settings"), tr("Settings"), url.to_string()) };
        v.push(hit(tr(name), sub, IconRef::Glyph(*glyph), kind, Act::Url(to), s - 45 + habit(url)));
    }
    for w in &st.wins {
        if q.chars().count() >= 3 {
            if let Some(s) = search::score_exact(q, &w.title).max(mistaken(&w.title)).filter(|s| *s > 100) {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                if v.iter().any(|h| matches!(&h.act, Act::Launch(app) if *app == id || h.title.eq_ignore_ascii_case(&w.title))) {
                    continue;
                }
                v.push(hit(&w.title, &st.app_name(&id), IconRef::App(id), tr("Open window"), Act::Window(w.hwnd), s - 70));
            }
        }
    }
    if let Some(u) = search::as_url(q) {
        v.push(hit(q, tr("Open in the browser"), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(u), 940));
    }
    let (name, url) = st.cfg.search.web(q);
    v.push(hit(q, &tr("Search with {}").replace("{}", name), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 40));
    sort(&mut v);
    v
}
/// The name a result is remembered by when it is chosen: apps, tools and pages of the settings. What is typed to find
/// anything else, the web above all, is nobody's business and is not written down.
pub fn habit(h: &Hit) -> Option<&str> {
    match &h.act {
        Act::Launch(id) => Some(id),
        Act::Url(u) => PAGES.iter().map(|p| p.2).find(|p| u == p || !p.contains(':') && u.ends_with(p)),
        _ => None,
    }
}
fn sort(v: &mut Vec<Hit>) {
    // Windows Search can return a portable executable as a file after it has
    // already appeared as an app. Only suppress the identical launch path.
    let mut paths: HashSet<_> = v
        .iter()
        .filter_map(|h| match &h.act {
            Act::Launch(id) if id.contains(":\\") => Some(id.to_lowercase()),
            _ => None,
        })
        .collect();
    v.retain(|h| match &h.icon {
        IconRef::File(p) => paths.insert(p.to_lowercase()),
        _ => true,
    });
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
}
/// Recompute search results after the app list changed, keeping file hits that arrived earlier.
pub fn refresh(st: &State, query: &str, previous: &[Hit]) -> Vec<Hit> {
    let mut v = results(st, query);
    if !v.is_empty() {
        v.extend(previous.iter().filter(|h| matches!(h.icon, IconRef::File(_))).cloned());
        sort(&mut v);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Notepad", "Notion", "Steam", "Calculator"].iter().map(|n| smooth_platform::apps::App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn verified_aliases_beat_prefixes_but_not_exact_programs() {
        let mut st = state();
        for (name, queries) in [
            ("哔哩哔哩", &["bl", "bili", "bilibili"][..]),
            ("微信", &["wx", "weixin", "wechat"]),
            ("Visual Studio Code", &["vscode", "vsc", "code"]),
            ("Google Chrome", &["chrome", "谷歌浏览器"]),
            ("Microsoft Edge", &["edge", "msedge"]),
            ("JKLink-v3.8", &["jk", "jk link", "jklink"]),
        ] {
            st.apps.push(App { name: name.into(), id: name.into(), ..Default::default() });
            for &q in queries {
                let other = format!("{q} Studio");
                st.apps.push(App { name: other.clone(), id: other.clone(), ..Default::default() });
                assert_eq!(results(&st, q)[0].title, name, "{q}");
            }
        }
        st.habits.learn("bili", "bili Studio", 1);
        assert_eq!(results(&st, "bili")[0].title, "bili Studio");
        st.habits = Default::default();
        st.apps.push(App { name: "Other".into(), id: "other".into(), target: r"C:\Tools\bili.exe".into(), ..Default::default() });
        assert_eq!(results(&st, "bili")[0].title, "Other");
        st.apps = vec![App { name: "Reader".into(), id: "other".into(), target: r"C:\WeChat\chrome.exe".into(), shared: true, ..Default::default() }].into();
        assert!(!["wx", "谷歌浏览器"].iter().any(|q| results(&st, q).iter().any(|h| h.title == "Reader")));
    }
    #[test]
    fn selected_file_and_menu_follow_identity_across_async_updates() {
        let mut st = state();
        st.results = results(&st, "note");
        let file = |name: &str| smooth_platform::files::Hit { name: name.into(), path: format!("C:\\{name}"), folder: false };
        files(&mut st, "note", &[file("notes.txt")]);
        let key = ResultKey::File(r"c:\notes.txt".into());
        st.selected = key.position(&st.results).unwrap();
        let old = st.selected;
        files(&mut st, "note", &[file("a"), file("Notes.txt")]);
        assert_ne!(old, st.selected);
        assert_eq!(st.results[st.selected].key(), key);
        assert_eq!(key.hit(&st).unwrap().title, "Notes.txt");
        files(&mut st, "note", &[]);
        assert!(key.hit(&st).is_none());
        let app = st.results[0].key();
        st.results.reverse();
        assert_eq!(app.hit(&st).unwrap().title, "Notepad");
        let mut h = st.results[0].clone();
        h.act = Act::Window(123);
        assert_eq!(h.key(), ResultKey::Window(123));
    }
    #[test]
    fn copy_answers_are_keyed_by_value() {
        let st = state();
        for (q, title, n) in [("32 f to c", "0 c", "0"), ("2小时 转 分钟", "120 分钟", "120"), ("1 GB to MB", "1000 MB", "1000"), ("2+2", "4", "4")] {
            let h = &results(&st, q)[0];
            assert_eq!(h.title, title);
            assert_eq!(h.key(), ResultKey::Value(n.into()));
            assert_eq!(h.primary(), "Copy result");
        }
    }
    #[test]
    fn the_obvious_answer_comes_first() {
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        assert_eq!(first("notep"), "Notepad");
        assert_eq!(first("2+2*3"), "8");
        assert_eq!(first("timer 10"), "Timer 10m");
        assert_eq!(first("таймер 10"), "Timer 10m");
        assert_eq!(first("таймер 1ч 30м"), "Timer 1h 30m");
        assert_eq!(first("yt lofi beats"), "YouTube: lofi beats");
        assert_eq!(first("rust-lang.org"), "rust-lang.org");
        assert_eq!(first("shut"), "Shut down");
        assert_eq!(first("how tall is the eiffel tower"), "how tall is the eiffel tower");
        assert!(results(&st, "  ").is_empty());
    }
    #[test]
    fn an_app_hidden_from_the_bar_can_be_pinned_there_again() {
        let mut st = state();
        st.cfg.bar.pins = Some(vec!["notion".into()]);
        let bar = |st: &State| with_app(st, "notion")[1].last().map(|a| a.1);
        assert_eq!(bar(&st), Some("Unpin from the bar"));
        st.cfg.bar.hidden_apps.push("notion".into());
        assert_eq!(bar(&st), Some("Pin to the bar"));
        assert_eq!(with_app(&st, "notion")[1][0].1, "Unpin from Start", "there it still is");
    }
    #[test]
    fn a_slip_finds_an_app_but_ends_no_session() {
        let st = state();
        assert_eq!(results(&st, "claculator")[0].title, "Calculator");
        for q in ["reset", "shot down", "sleap"] {
            assert!(!results(&st, q).iter().any(|h| matches!(h.act, Act::Session(_))), "{q}");
        }
        assert!(matches!(results(&st, "restart")[0].act, Act::Session(Session::Restart)));
    }
    #[test]
    fn the_wrong_layout_finds_the_same() {
        let mut st = state();
        (st.apps[0].name, st.apps[1].name) = ("Discord".into(), "Блокнот".into());
        for (typed, found) in [("вшысщкв", "Discord"), (",kjryjn", "Блокнот"), ("ыщгтв", "Sound")] {
            assert_eq!(results(&st, typed)[0].title, found);
        }
        assert!(!results(&st, "куыефке").iter().any(|h| matches!(h.act, Act::Session(_))), "that is restart");
        st.apps[2].name = "вшысщкв".into();
        assert_eq!(results(&st, "вшысщкв")[0].title, "вшысщкв");
    }
    #[test]
    fn a_hit_uses_the_matched_app_for_its_name_and_actions() {
        let st = state();
        let app = App { id: "notes".into(), name: "Notes".into(), target: r"C:\Notes\notes.exe".into(), remove: Remove::Entry(Default::default()), ..Default::default() };
        let h = app_hit(&app, &app.name, 100);
        let mut st = st;
        st.apps.push(app.clone());
        assert_eq!(h.title, app.name);
        assert!(h.actions(&st).iter().any(|m| matches!(&m.2, Act::Reveal(path) if path == &app.target)));
        assert!(h.actions(&st).iter().any(|m| matches!(&m.2, Act::Open(What::Menu(Menu::Uninstall(id))) if id == &app.id)));
    }
    #[test]
    fn what_was_chosen_before_comes_first() {
        let mut st = state();
        let first = |st: &State, q: &str| results(st, q)[0].title.clone();
        assert_eq!(first(&st, "not"), "Notion");
        let chosen = results(&st, "not").into_iter().find(|h| h.title == "Notepad").unwrap();
        st.habits.learn("not", habit(&chosen).unwrap(), 1);
        assert_eq!((first(&st, "not"), first(&st, "no"), first(&st, "noti")), ("Notepad".into(), "Notepad".into(), "Notion".into()));
        assert!(results(&st, "zzzz").iter().all(|h| habit(h).is_none()), "the web is not remembered");
    }
    #[test]
    fn settings_answer_to_what_people_call_them() {
        let st = state();
        for (q, name) in [
            ("dark mode", "Colours"),
            ("resolution", "Display"),
            ("add or remove", "Installed apps"),
            ("bitlocker", "Device encryption"),
            ("environment var", "Advanced system settings"),
            ("restore point", "Create a restore point"),
            ("time zone", "Date and time"),
        ] {
            let found: Vec<_> = results(&st, q).into_iter().filter(|h| h.title == name).collect();
            assert!(found.len() == 1 && results(&st, q)[0].title == name, "{q}");
        }
        assert!(!results(&st, "rkm").iter().any(|h| h.title == "Colours"), "letters here and there are not enough");
    }
    #[test]
    fn a_page_is_found_with_windows_in_front() {
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        for (typed, page) in [
            ("windows recovery", "Recovery"),
            ("Windows restore point", "Create a restore point"),
            ("windows bluetooth", "Bluetooth and devices"),
            ("windows sound", "Sound"),
            ("windows update", "Windows Update"),
        ] {
            assert_eq!(first(typed), page, "{typed}");
        }
        assert!(!results(&st, "windows notepad").iter().any(|h| h.title == "Notepad"), "only what belongs to Windows");
    }
    #[test]
    fn portable_apps_match_across_separators_and_filename_words() {
        let mut st = state();
        let exe = r"C:\Desktop\04_社交与语音\JKLink-v3.8.exe";
        st.apps.push(App { id: exe.into(), name: "JKLink-v3.8".into(), target: exe.into(), ..Default::default() });
        for q in ["jk", "jk link", "jklink", "jk-link", "JK_LINK", "link jk", "jk-link v38"] {
            let first = &results(&st, q)[0];
            assert_eq!(first.title, "JKLink-v3.8", "{q}");
            assert_eq!(habit(first), Some(exe));
            assert!(matches!(&first.icon, IconRef::App(id) if id == exe));
        }
        let app = st.apps.last_mut().unwrap();
        app.name = "Voice Chat".into();
        for q in ["voicechat", "voice-chat", "chat jk", "jk link", "jk-link"] {
            assert_eq!(results(&st, q)[0].title, "Voice Chat", "{q}");
        }
        for q in ["jk unrelated", "社交 jk", "jk+link"] {
            assert!(!results(&st, q).iter().any(|h| h.title == "Voice Chat"), "{q}");
        }
    }
    #[test]
    fn pinyin_launches_apps_without_displacing_names_programs_or_habits() {
        let mut st = state();
        let mut add = |name: &str, target: &str| st.apps.push(App { id: name.into(), name: name.into(), target: target.into(), ..Default::default() });
        for name in ["微信", "哔哩哔哩", "AI 录音笔", "网易云音乐", "5e对战平台", "文件资源管理器", "计算器", "设置", "JKLink-v3.8", "健康", "QQ", "球球", "Microsoft Edge"]
        {
            add(name, "");
        }
        add("命令提示符", r"C:\Windows\System32\cmd.exe");
        add("注册表编辑器", r"C:\Windows\regedit.exe");
        for (q, name) in [
            ("wx", "微信"),
            ("weixin", "微信"),
            ("bl", "哔哩哔哩"),
            ("blbl", "哔哩哔哩"),
            ("bili", "哔哩哔哩"),
            ("bilibili", "哔哩哔哩"),
            ("lyb", "AI 录音笔"),
            ("ailyb", "AI 录音笔"),
            ("luyinbi", "AI 录音笔"),
            ("wyy", "网易云音乐"),
            ("wangyiyun", "网易云音乐"),
            ("zyglq", "文件资源管理器"),
            ("wjzyglq", "文件资源管理器"),
            ("jsq", "计算器"),
            ("sz", "设置"),
            ("5edzpt", "5e对战平台"),
            ("dzpt", "5e对战平台"),
            ("jk", "JKLink-v3.8"),
            ("edge", "Microsoft Edge"),
            ("qq", "QQ"),
            ("cmd", "命令提示符"),
            ("regedit", "注册表编辑器"),
        ] {
            assert_eq!(results(&st, q)[0].title, name, "{q}");
        }
        st.apps.push(App { id: "repair".into(), name: "维修".into(), ..Default::default() });
        st.habits.learn("wx", "repair", 1);
        assert_eq!(results(&st, "wx")[0].title, "维修");
        st.apps.push(App { id: "wx".into(), name: "WX Editor".into(), ..Default::default() });
        assert_eq!(results(&st, "wx")[0].title, "维修");
        st.habits = Default::default();
        assert_eq!(results(&st, "wx")[0].title, "微信");
    }
    #[test]
    fn windows_english_display_names_still_answer_to_chinese_queries() {
        let mut st = state();
        st.apps = [
            ("File Explorer", smooth_core::tasks::EXPLORER),
            ("Calculator", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            ("雷神加速器", "accelerator"),
            ("NARAKA: BLADEPOINT", "steam:1"),
            ("哔哩哔哩", "BiliBiliPC"),
        ]
        .into_iter()
        .map(|(name, id)| App { name: name.into(), id: id.into(), ..Default::default() })
        .collect();
        for (q, title, i) in [("zyglq", "文件资源管理器", 0), ("wjzyglq", "文件资源管理器", 0), ("jsq", "计算器", 1), ("bl", "哔哩哔哩", 4), ("calc", "Calculator", 1)] {
            let h = &results(&st, q)[0];
            assert_eq!(h.title, title, "{q}");
            assert_eq!(habit(h), Some(st.apps[i].id.as_str()));
            assert_eq!(results(&st, title)[0].title, title);
        }
    }
    #[test]
    fn a_localised_app_can_be_found_by_its_registered_name() {
        let mut st = state();
        st.apps.push(App { id: "BiliBiliPC".into(), name: "哔哩哔哩".into(), target: r"C:\Program Files\bilibili\哔哩哔哩.exe".into(), ..Default::default() });
        assert_eq!(results(&st, "bilibili")[0].title, "哔哩哔哩");
    }
    #[test]
    fn a_program_is_found_by_its_file() {
        let mut st = state();
        for (id, name, target) in [("git", "Git CMD", r"C:\Git\git-cmd.exe"), ("cmd", "Eingabeaufforderung", r"C:\Windows\System32\cmd.exe"), ("chat", "Chat", r"C:\Chat\Update.exe")] {
            st.apps.push(App { id: id.into(), name: name.into(), target: target.into(), ..Default::default() });
        }
        for (q, name) in [("cmd", "Eingabeaufforderung"), ("CMD.exe", "Eingabeaufforderung"), ("git cmd", "Git CMD"), ("devmgmt.msc", "Device Manager"), ("diskmgmt", "Disk Management")] {
            assert_eq!(results(&st, q)[0].title, name, "{q}");
        }
        assert!(!results(&st, "update").iter().any(|h| h.title == "Chat"));
    }
    #[test]
    fn tools_of_windows_are_found_once() {
        let mut st = state();
        let hits = |st: &State| results(st, "device man").into_iter().filter(|h| h.title.starts_with("Device")).collect::<Vec<_>>();
        let found = hits(&st);
        assert!(matches!(&found[..], [Hit { act: Act::Url(u), .. }] if u.to_lowercase().ends_with(r"\system32\devmgmt.msc")), "by its full path");
        assert_eq!(habit(&found[0]), Some("devmgmt.msc"));
        // Some have it in their Start menu.
        (st.apps[0].name, st.apps[0].target) = ("Device Manager".into(), r"C:\Windows\system32\devmgmt.msc".into());
        assert!(matches!(&hits(&st)[..], [Hit { act: Act::Launch(_), .. }]));
    }
    #[test]
    fn what_win_x_offers_is_found_by_its_name() {
        let st = state();
        for name in [
            "Installed apps",
            "Power options",
            "Event Viewer",
            "About this PC",
            "Device Manager",
            "Network connections",
            "Disk Management",
            "Computer Management",
            "Services",
            "Task Manager",
            "Run",
            "Show desktop",
        ] {
            assert_eq!(results(&st, name)[0].title, name);
        }
    }
    #[test]
    fn hibernate_is_found_only_while_windows_has_it() {
        let mut st = state();
        let found = |st: &State| results(st, "hiber").iter().any(|h| matches!(h.act, Act::Session(Session::Hibernate)));
        assert!(!found(&st));
        st.can_hibernate = true;
        assert!(found(&st));
    }
    #[test]
    fn app_aliases_and_maintenance_links_do_not_fill_the_list() {
        let mut st = state();
        let app = |name: &str, id: &str, exe: &str| smooth_platform::apps::App { id: id.into(), name: name.into(), target: exe.into(), ..Default::default() };
        st.apps = vec![
            app("Microsoft Edge", "{versioned}", r"C:\V2\Edge.exe"),
            app("Microsoft Edge", "MSEdge", r"C:\Edge.exe"),
            app("Microsoft Edge browser", "alias", "c:/EDGE.exe"),
            app("Microsoft Edge Help", "manual", ""),
            app("Uninstall Microsoft Edge", "gone", ""),
            app("AI  录音笔", "voice", ""),
            app("AI 录音笔", "voice2", ""),
            app("AI Studio", "studio", ""),
        ]
        .into();
        let apps = |q: &str| results(&st, q).into_iter().filter_map(|h| if let Act::Launch(id) = h.act { Some(id) } else { None }).collect::<Vec<_>>();
        assert_eq!(apps("edge"), ["MSEdge"]);
        assert_eq!(apps("录音笔").len(), 1);
        assert_eq!(apps("ai").len(), 2);
        for name in ["ODBC Data Sources (64-bit)", "Add a new TAP adapter", "Repair Edge", "ReadMe", "Diagnostics", "卸载哔哩哔哩"] {
            assert!(auxiliary(name, ""), "{name}");
        }
        assert!(!auxiliary("Helper Studio", ""));
    }

    #[test]
    fn the_file_index_cannot_repeat_a_portable_app() {
        let mut st = state();
        let id = r"C:\Desktop\Tools\Portable.exe";
        st.apps.push(App { id: id.into(), name: "Portable".into(), target: id.into(), ..Default::default() });
        st.results = results(&st, "portable");
        let file = |path: &str| smooth_platform::files::Hit { name: "Portable.exe".into(), path: path.to_string(), folder: false };
        files(&mut st, "portable", &[file(&id.to_lowercase()), file(r"D:\Other\Portable.exe")]);
        assert!(matches!(st.results[0].act, Act::Launch(_)));
        assert_eq!(st.results.iter().filter(|h| matches!(h.icon, IconRef::File(_))).count(), 1);
    }

    #[test]
    fn recent_and_indexed_files_share_one_result_below_the_app() {
        let mut st = state();
        st.recent = vec![("notepad.txt".into(), r"C:\Notepad.txt".into())];
        st.results = results(&st, "notepad");
        files(&mut st, "notepad", &[smooth_platform::files::Hit { name: "notepad.txt".into(), path: r"c:\notepad.txt".into(), folder: false }]);
        assert!(matches!(st.results[0].act, Act::Launch(_)));
        assert_eq!(st.results.iter().filter(|h| matches!(h.icon, IconRef::File(_))).count(), 1);
    }

    #[test]
    fn pinning_from_the_results_can_be_taken_back() {
        let mut st = state();
        st.results = results(&st, "notep");
        let can = |st: &State, on: bool| st.results[0].actions(st).iter().any(|m| matches!(&m.2, Act::StartPin(id, x) if id == "notepad" && *x == on));
        assert!(can(&st, true) && !can(&st, false));
        st.cfg.bar.start_pins = Some(smooth_core::start::StartPins::from_bar(&["notepad".into()]));
        assert!(can(&st, false) && !can(&st, true));
        let pins = st.cfg.bar.start_pins.as_mut().unwrap();
        use smooth_core::start::Tile;
        pins.set_pin("notion", true);
        pins.group(&Tile::App("notepad".into()), &Tile::App("notion".into()), "Tools");
        assert!(can(&st, false) && !can(&st, true));
        st.cfg.bar.start_pins.as_mut().unwrap().set_pin("notepad", false);
        assert!(can(&st, true) && !can(&st, false));
        assert!(st.results.iter().filter(|h| !matches!(h.act, Act::Launch(_))).all(|h| h.actions(&st).is_empty()));
    }
    #[test]
    fn an_app_can_be_found_and_removed() {
        let mut st = state();
        let what = |st: &State, id: &str| with_app(st, id).concat().iter().map(|m| m.1).collect::<Vec<_>>();
        let (at, off) = ("Open file location", "Uninstall…");
        assert!(![at, off].iter().any(|t| what(&st, "notepad").contains(t)));
        (st.apps[0].target, st.apps[0].remove) = (r"C:\Notes\n.exe".into(), Remove::Entry(Default::default()));
        assert!([at, off].iter().all(|t| what(&st, "notepad").contains(t)));
        // Nothing goes without a question.
        assert!(with_app(&st, "notepad")[2].iter().all(|m| matches!(&m.2, Act::Open(What::Menu(Menu::Uninstall(id))) if id == "notepad")));
        (st.apps[1].id, st.apps[1].place) = ("Notion_x!App".into(), r"C:\Apps\Notion".into());
        assert!([at, "App settings"].iter().all(|t| what(&st, "Notion_x!App").contains(t)));
        assert!(what(&st, r"D:\tool.exe").contains(&at));
    }
    /// Reads the sources, so that no text of the interface is forgotten.
    #[test]
    fn everything_has_a_translation() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if f.path().extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(f.path()).unwrap();
                    out.extend(s.split("tr(\"").skip(1).filter_map(|t| Some(t[..t.find("\")")?].to_string())));
                }
            }
        }
        let mut all: Vec<String> = PAGES.iter().flat_map(|p| [p.0, p.1]).filter(|t| !t.is_empty()).map(String::from).collect();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        all.retain(|t| !t.contains("\").skip"));
        assert!(all.len() > 300);
        let missing: Vec<_> = all.iter().filter(|t| !smooth_core::i18n::known(t)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    #[test]
    fn the_web_is_always_an_option() {
        assert!(results(&state(), "zzzz").iter().any(|h| matches!(&h.act, Act::Url(u) if u.contains("zzzz"))));
    }
    #[test]
    fn refresh_drops_uninstalled_apps_and_keeps_files() {
        let mut st = state();
        let mut prev = results(&st, "notep");
        prev.push(file_hit(&smooth_platform::files::Hit { name: "notes.txt".into(), path: r"C:\notes.txt".into(), folder: false }));
        st.apps.retain(|a| a.id != "notepad");
        let after = refresh(&st, "notep", &prev);
        assert!(!after.iter().any(|h| matches!(&h.act, Act::Launch(id) if id == "notepad")));
        assert!(after.iter().any(|h| matches!(&h.icon, IconRef::File(p) if p == r"C:\notes.txt")));
    }
}
