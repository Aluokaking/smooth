//! Ranking for Start and Alt+Tab: accent-blind, forgiving, and fast enough to run on every key.

pub fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'ą' | 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ă' | 'ā' | 'ả' | 'ạ' => 'a',
        'ằ' | 'ẳ' | 'ẵ' | 'ắ' | 'ặ' | 'ầ' | 'ẩ' | 'ẫ' | 'ấ' | 'ậ' => 'a',
        'ć' | 'ç' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'ę' | 'é' | 'è' | 'ê' | 'ë' | 'ě' | 'ē' | 'ė' | 'ẻ' | 'ẽ' | 'ẹ' | 'ề' | 'ể' | 'ễ' | 'ế' | 'ệ' => 'e',
        'ğ' | 'ģ' => 'g',
        'í' | 'ì' | 'î' | 'ï' | 'ı' | 'ī' | 'į' | 'ỉ' | 'ĩ' | 'ị' => 'i',
        'ķ' => 'k',
        'ł' | 'ľ' | 'ĺ' | 'ļ' => 'l',
        'ń' | 'ñ' | 'ň' | 'ņ' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ő' | 'ỏ' | 'ọ' => 'o',
        'ồ' | 'ổ' | 'ỗ' | 'ố' | 'ộ' | 'ơ' | 'ờ' | 'ở' | 'ỡ' | 'ớ' | 'ợ' => 'o',
        'ř' | 'ŕ' => 'r',
        'ś' | 'š' | 'ß' | 'ș' | 'ş' => 's',
        'ť' | 'ț' | 'ţ' => 't',
        'ú' | 'ù' | 'û' | 'ü' | 'ů' | 'ű' | 'ū' | 'ų' | 'ủ' | 'ũ' | 'ụ' => 'u',
        'ư' | 'ừ' | 'ử' | 'ữ' | 'ứ' | 'ự' => 'u',
        'ź' | 'ż' | 'ž' => 'z',
        'ý' | 'ÿ' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
        'ё' => 'е',
        'ά' => 'α',
        'έ' => 'ε',
        'ή' => 'η',
        'ί' | 'ϊ' | 'ΐ' => 'ι',
        'ό' => 'ο',
        'ύ' | 'ϋ' | 'ΰ' => 'υ',
        'ώ' => 'ω',
        'ς' => 'σ',
        // Arabic is typed without the signs on its letters, and a Persian keyboard has two letters of its own.
        'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
        'ي' | 'ى' | 'ئ' => 'ی',
        'ك' => 'ک',
        'ة' => 'ه',
        'ؤ' => 'و',
        '\u{660}'..='\u{669}' | '\u{6f0}'..='\u{6f9}' => (b'0' + (c as u32 & 15) as u8) as char,
        c => c,
    }
}

/// Letters that stand for two are written out: `Straße` has the ones of `Strasse`.
fn both(c: char) -> Option<[char; 2]> {
    Some(match c {
        'ß' | 'ẞ' => ['s', 's'],
        'æ' => ['a', 'e'],
        'Æ' => ['A', 'e'],
        'œ' => ['o', 'e'],
        'Œ' => ['O', 'e'],
        _ => return None,
    })
}
/// Some keyboards write an accent behind its letter, as a character of its own. So are the short vowels of Arabic, the line
/// that makes a word longer, and what keeps two Persian letters apart, which many leave out.
fn accent(c: &char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{640}' | '\u{64b}'..='\u{65f}' | '\u{670}' | '\u{200c}')
}
fn letters(text: &str) -> Vec<char> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars().filter(|c| !accent(c)) {
        match both(c) {
            Some(two) => out.extend(two),
            None => out.push(c),
        }
    }
    out
}
/// A text the way it is compared: small letters without accents.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().filter(|c| !accent(c)) {
        match both(c) {
            _ if c.is_ascii() => out.push(c.to_ascii_lowercase()),
            Some(two) => out.extend(two.map(fold)),
            None => out.push(fold(c)),
        }
    }
    out
}

/// The same keys on the other layout, English for Russian and Russian for English: `вшысщкв` is `discord`.
pub fn other_layout(query: &str) -> Option<String> {
    const EN: &str = "`qwertyuiop[]asdfghjkl;',.zxcvbnm~QWERTYUIOP{}ASDFGHJKL:\"<>ZXCVBNM";
    const RU: &str = "ёйцукенгшщзхъфывапролджэбюячсмитьЁЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭБЮЯЧСМИТЬ";
    let mut typed = query.chars().filter(|c| c.is_alphabetic());
    let latin = typed.next()?.is_ascii();
    if typed.next().is_none() || query.contains(['/', '\\', '@']) || as_url(query).is_some() {
        return None;
    }
    let (from, to) = if latin { (EN, RU) } else { (RU, EN) };
    let same = |c: char| c.is_whitespace() || c.is_ascii_digit() || "-_!%*()=+".contains(c);
    query.chars().map(|c| if same(c) { Some(c) } else { from.chars().zip(to.chars()).find(|x| x.0 == c).map(|x| x.1) }).collect()
}

/// Higher is better; `None` when `query` does not match. Every query word must match somewhere, each may have one slip.
pub fn score(query: &str, name: &str) -> Option<i32> {
    rank(query, name, true)
}
/// The same without slips: for what must not happen by mistake, and for long texts, where something always looks alike.
pub fn score_exact(query: &str, name: &str) -> Option<i32> {
    rank(query, name, false)
}
fn rank(query: &str, name: &str, slips: bool) -> Option<i32> {
    let name = Name::new(name);
    name.rank(&query_words(query), slips)
}

fn query_words(query: &str) -> Vec<Vec<char>> {
    query.split_whitespace().map(|s| plain(s).chars().collect::<Vec<_>>()).filter(|w| !w.is_empty()).collect()
}

struct Name {
    low: Vec<char>,
    start: Vec<bool>,
}

impl Name {
    fn new(name: &str) -> Self {
        let name = letters(name);
        let low: Vec<char> = name.iter().map(|&c| fold(c)).collect();
        let start = (0..low.len())
            .map(|i| i == 0 || !low[i - 1].is_alphanumeric() || (name[i].is_uppercase() && name[i - 1].is_lowercase()) || (low[i].is_ascii_digit() && !low[i - 1].is_ascii_digit()))
            .collect();
        Self { low, start }
    }
    fn rank(&self, words: &[Vec<char>], slips: bool) -> Option<i32> {
        let start = |i: usize| self.start[i];
        let mut total = 0;
        for q in words {
            total += word_score(q, &self.low, &start).or_else(|| (slips && slipped(q, &self.low, &start)).then_some(80))?;
        }
        (!words.is_empty()).then_some(total - (self.low.len() as i32) / 4)
    }
}

/// Whether each word of `query` is somewhere in one of the texts.
pub fn mentions(query: &str, texts: &[&str]) -> bool {
    let texts: Vec<String> = texts.iter().map(|t| plain(t)).collect();
    query.split_whitespace().map(plain).all(|w| texts.iter().any(|t| t.contains(&w)))
}

fn word_score(q: &[char], low: &[char], start: &dyn Fn(usize) -> bool) -> Option<i32> {
    let n = q.len();
    if n > low.len() {
        return None;
    }
    let mut best: Option<i32> = None;
    for i in 0..=low.len() - n {
        if low[i..i + n] == *q {
            let s = if i == 0 && n == low.len() {
                1000
            } else if i == 0 {
                800
            } else if start(i) {
                600
            } else {
                300 - i.min(40) as i32
            };
            best = best.max(Some(s + n as i32 * 4));
        }
    }
    if best.is_some() {
        return best;
    }
    // Initials: "vsc" finds Visual Studio Code.
    if n >= 2 && (0..low.len()).filter(|&i| low[i].is_alphanumeric() && start(i)).map(|i| low[i]).take(n).eq(q.iter().copied()) {
        return Some(500 + n as i32 * 4);
    }
    // Letters in order, starting at a word, without big holes.
    if n < 3 {
        return None;
    }
    (0..low.len())
        .filter(|&i| low[i] == q[0] && start(i))
        .filter_map(|s| {
            let (mut at, mut gaps) = (s, 0i32);
            for &c in &q[1..] {
                let next = low[at + 1..].iter().position(|&x| x == c)?;
                gaps += next as i32;
                at += next + 1;
            }
            (gaps <= n as i32).then_some(200 - gaps * 15)
        })
        .max()
}

/// The first letter has to be right, and short words are taken at their word: that keeps the noise out. What is found
/// like this comes after everything that was typed right.
fn slipped(q: &[char], low: &[char], start: &dyn Fn(usize) -> bool) -> bool {
    q.len() >= 4 && (0..low.len()).any(|i| low[i] == q[0] && start(i) && slip(&q[1..], &low[i + 1..], true))
}
/// Whether `q` begins `name` but for one slip, if there is one to `spare`: a wrong letter, one too many,
/// one left out, or two the wrong way round.
fn slip(q: &[char], name: &[char], spare: bool) -> bool {
    match (q, name) {
        ([], _) => true,
        ([_], []) => spare,
        (_, []) => false,
        ([a, q @ ..], [b, name @ ..]) if a == b => slip(q, name, spare),
        _ if !spare => false,
        _ => {
            slip(&q[1..], &name[1..], false)
                || slip(&q[1..], name, false)
                || slip(q, &name[1..], false)
                || (q.len() > 1 && name.len() > 1 && q[0] == name[1] && q[1] == name[0] && slip(&q[2..], &name[2..], false))
        }
    }
}

/// What only starts other programs says nothing about the app.
fn program(target: &str) -> Option<(&str, &str)> {
    const STARTERS: [&str; 11] = ["update", "launcher", "rundll32", "msiexec", "java", "javaw", "wscript", "cscript", "conhost", "chrome_proxy", "msedge_proxy"];
    let file = target.rsplit(['\\', '/']).next()?;
    let (name, end) = file.rsplit_once('.')?;
    let one_of = |all: &[&str], s: &str| all.iter().any(|a| s.eq_ignore_ascii_case(a));
    if !one_of(&["exe", "msc", "cpl"], end) || one_of(&STARTERS, name) {
        return None;
    }
    Some((name, file))
}

/// An app by the file of its program, as people know it from elsewhere: `cmd`, `regedit`, `services.msc`.
pub fn program_score(query: &str, target: &str) -> Option<i32> {
    let (name, file) = program(target)?;
    file_score(query, name, file)
}

fn file_score(query: &str, name: &str, file: &str) -> Option<i32> {
    if name.eq_ignore_ascii_case(query) || file.eq_ignore_ascii_case(query) {
        return Some(1000);
    }
    (query.len() > 1 && file.get(..query.len()).is_some_and(|f| f.eq_ignore_ascii_case(query))).then_some(290)
}

fn syllable(c: char) -> Option<&'static str> {
    static INDEX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pinyin.bin"));
    static SYLLABLES: &[&str] = include!(concat!(env!("OUT_DIR"), "/syllables.rs"));
    let at = (c as usize).checked_sub(0x3400)? * 2;
    let id = u16::from_le_bytes(INDEX.get(at..at + 2)?.try_into().ok()?);
    (id != 0).then(|| SYLLABLES[id as usize])
}

/// A contiguous spelling or initials, starting on a syllable boundary. Keep
/// Latin runs intact (AI录音笔), but allow starting at any Han character.
/// No typo correction, single-letter guesses or matching inside a syllable.
pub fn pinyin(query: &str) -> impl Fn(&str) -> Option<i32> {
    let q = phonetic_query(query);
    move |name| {
        let q = q.as_deref()?;
        Reading::new(name)?.score(q)
    }
}

fn phonetic_query(query: &str) -> Option<String> {
    let q: String = query.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_ascii_lowercase()).collect();
    (q.len() >= 2 && q.bytes().all(|b| b.is_ascii_alphanumeric()) && q.bytes().any(|b| b.is_ascii_alphabetic())).then_some(q)
}

struct Reading {
    full: String,
    initials: String,
    starts: Vec<(usize, usize)>,
}
impl Reading {
    fn new(name: &str) -> Option<Self> {
        if name.is_ascii() {
            return None;
        }
        let mut full = String::with_capacity(name.len());
        let mut initials = String::with_capacity(name.len());
        let mut starts = Vec::new();
        let mut prev = ' ';
        let mut chars = name.chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_ascii_alphanumeric() {
                full.push(c.to_ascii_lowercase());
                initials.push(c.to_ascii_lowercase());
            } else if let Some(s) = syllable(c) {
                starts.push((full.len(), initials.len()));
                let s = match (prev, c, chars.peek().copied()) {
                    ('音', '乐' | '樂', _) => "yue",
                    ('银' | '銀', '行', _) | (_, '行', Some('业' | '業')) => "hang",
                    (_, '重', Some('庆' | '慶')) => "chong",
                    (_, '长' | '長', Some('沙' | '安')) => "chang",
                    _ => s,
                };
                full.push_str(s);
                initials.push(s.as_bytes()[0] as char);
            } else if c.is_alphanumeric() {
                full.push(' ');
                initials.push(' ');
            }
            prev = c;
        }
        (!starts.is_empty()).then_some(Self { full, initials, starts })
    }
    fn score(&self, q: &str) -> Option<i32> {
        let first = self.starts[0].0;
        if first == 0 && [&self.full, &self.initials].iter().any(|s| s.strip_prefix(q) == Some(q)) {
            return Some(645);
        }
        let rank = |s: &str, base| s.starts_with(q).then_some(base + if s == q { 30 } else { 0 });
        let whole = (q.len() > first).then(|| rank(&self.full, 400).max(rank(&self.initials, 395))).flatten();
        whole.or_else(|| self.starts.iter().find_map(|&(f, i)| rank(&self.full[f..], 355).max(rank(&self.initials[i..], 350))))
    }
}

fn compact(s: &str) -> String {
    let mut text = plain(s);
    text.retain(char::is_alphanumeric);
    text
}

/// Recognise whole display names, registered IDs or executable stems. Never
/// infer a product from a folder, a shared browser executable or a prefix.
fn aliases(name: &str, id: &str, stem: &str) -> &'static [&'static str] {
    let jk = |s: &str| s == "jklink" || s.strip_prefix("jklinkv").is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()));
    match name {
        "哔哩哔哩" | "嗶哩嗶哩" | "bilibili" | "bilibilipc" => &["bili", "bl", "bilibili"],
        "微信" | "wechat" | "weixin" => &["wx", "wechat", "weixin"],
        "visualstudiocode" | "vscode" => &["vscode", "vsc", "code"],
        "googlechrome" | "谷歌浏览器" => &["chrome", "谷歌浏览器"],
        "microsoftedge" => &["edge", "msedge"],
        _ if jk(name) || jk(stem) => &["jk", "jklink"],
        _ if id.eq_ignore_ascii_case("BiliBiliPC") || matches!(stem, "bilibili" | "哔哩哔哩") => &["bili", "bl", "bilibili"],
        _ if matches!(stem, "wechat" | "weixin") => &["wx", "wechat", "weixin"],
        _ if id.eq_ignore_ascii_case("Microsoft.VisualStudioCode") || stem == "code" => &["vscode", "vsc", "code"],
        _ if id.eq_ignore_ascii_case("Chrome") || stem == "chrome" => &["chrome", "谷歌浏览器"],
        _ if id.eq_ignore_ascii_case("MSEdge") || stem == "msedge" => &["edge", "msedge"],
        _ => &[],
    }
}

pub struct AppKey {
    name: Name,
    compact: String,
    stem: String,
    /// Original filename and the byte offset of its extension, for exact matches.
    program: Option<(String, usize)>,
    /// Only unqualified registered IDs can stand in for a localized name.
    short_id: Option<String>,
    aliases: &'static [&'static str],
    reading: Option<Reading>,
}

impl AppKey {
    pub fn new(name: &str, target: &str, id: &str) -> Self {
        let key = compact(name);
        let file = program(target);
        let stem = file.map(|(stem, _)| compact(stem)).unwrap_or_default();
        Self {
            name: Name::new(name),
            aliases: aliases(&key, id, &stem),
            compact: key,
            stem,
            program: file.map(|(name, file)| (file.to_string(), name.len())),
            short_id: (id.len() >= 3 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| id.to_ascii_lowercase()),
            reading: Reading::new(name),
        }
    }
}

pub struct AppQuery<'a> {
    raw: &'a str,
    words: Vec<Vec<char>>,
    mistaken: Option<Vec<Vec<char>>>,
    phonetic: Option<String>,
    pieces: Vec<String>,
    compact: String,
}

impl<'a> AppQuery<'a> {
    pub fn new(query: &'a str, other: Option<&str>) -> Self {
        let pieces: Vec<_> = query.split_whitespace().map(compact).filter(|w| !w.is_empty()).collect();
        let mut key = pieces.concat();
        if key.chars().count() < 2 || !query.chars().all(|c| c.is_alphanumeric() || c.is_whitespace() || matches!(c, '-' | '_' | '.')) {
            key.clear();
        }
        Self { raw: query, words: query_words(query), mistaken: other.map(query_words), phonetic: phonetic_query(query), pieces, compact: key }
    }
    pub fn phonetic(&self, key: &AppKey) -> Option<i32> {
        key.reading.as_ref()?.score(self.phonetic.as_deref()?)
    }
    pub fn exact(&self, key: &AppKey) -> Option<i32> {
        key.name.rank(&self.words, false).max(self.phonetic(key))
    }
    pub fn literal(&self, key: &AppKey) -> Option<i32> {
        let other = self.mistaken.as_ref().and_then(|q| key.name.rank(q, false)).map(|s| s - 90);
        let file = key.program.as_ref().and_then(|(file, end)| file_score(self.raw, &file[..*end], file));
        key.name.rank(&self.words, true).max(other).max(self.alias(key)).max(file)
    }
    fn alias(&self, key: &AppKey) -> Option<i32> {
        let q = self.compact.as_str();
        if q.is_empty() {
            return None;
        }
        if key.compact == q {
            return Some(960);
        }
        if key.aliases.contains(&q) {
            // Literal ranking sums scores across query words (e.g. "jk link").
            return Some(910 * self.words.len() as i32);
        }
        if key.compact.starts_with(q) {
            return Some(760);
        }
        if key.stem == q {
            return Some(930);
        }
        if q.len() >= 3 && key.short_id.as_ref().is_some_and(|id| id.starts_with(q)) {
            return Some(450);
        }
        (key.compact.contains(q) || key.stem.contains(q) || self.pieces.len() > 1 && self.pieces.iter().all(|w| key.compact.contains(w) || key.stem.contains(w))).then_some(270)
    }
}

/// `yt lofi` and friends. Returns the label and the address.
pub fn shortcut(query: &str) -> Option<(&'static str, String)> {
    let (key, rest) = query.trim().split_once(char::is_whitespace)?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    let (name, base) = match key.to_lowercase().as_str() {
        "yt" => ("YouTube", "https://www.youtube.com/results?search_query="),
        "gh" => ("GitHub", "https://github.com/search?q="),
        "wiki" | "w" => return Some(("Wikipedia", wikipedia(crate::i18n::language_code(), rest))),
        "maps" => ("Google Maps", "https://www.google.com/maps/search/"),
        "so" => ("Stack Overflow", "https://stackoverflow.com/search?q="),
        "crates" => ("crates.io", "https://crates.io/search?q="),
        _ => return None,
    };
    Some((name, format!("{base}{}", encode(rest))))
}

/// The one in the language on the screen. Both kinds of Chinese share one.
fn wikipedia(code: &str, what: &str) -> String {
    let language = code.split('-').next().unwrap_or(code);
    format!("https://{language}.wikipedia.org/w/index.php?search={}", encode(what))
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `example.com/x`, `localhost:3000` or `192.168.1.1` typed into search is an address, `file.txt` is not.
pub fn as_url(q: &str) -> Option<String> {
    let q = q.trim();
    if q.contains(char::is_whitespace) {
        return None;
    }
    for scheme in ["https://", "http://"] {
        if q.get(..scheme.len()).is_some_and(|s| s.eq_ignore_ascii_case(scheme)) {
            // A local host can be just one letter. A path or query alone is not a host.
            let authority = q[scheme.len()..].split(['/', '?', '#']).next()?;
            let host = authority.rsplit('@').next()?;
            return (!host.is_empty() && !host.starts_with(':')).then(|| q.to_string());
        }
    }
    let host = q.split(['/', '?', '#']).next()?;
    let (host, port) = host.split_once(':').unwrap_or((host, "443"));
    port.parse::<u16>().ok()?;
    // Things on this PC or in the house seldom have a certificate.
    if host.eq_ignore_ascii_case("localhost") {
        return Some(format!("http://{q}"));
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        let near = ip.is_loopback() || ip.is_private() || ip.is_link_local();
        return Some(format!("{}://{q}", if near { "http" } else { "https" }));
    }
    let tld = host.rsplit('.').next()?.to_ascii_lowercase();
    // Besides these the countries that speak a language of the interface, but not `py` and `do`: those are files.
    let known = [
        "com", "org", "net", "io", "dev", "pl", "eu", "de", "uk", "app", "ai", "gg", "tv", "me", "co", "gov", "edu", "xyz", "rs", "ar", "at", "bo", "br", "by", "ch", "cl", "cn", "cr", "cu", "cz",
        "ec", "es", "fr", "gt", "hk", "hn", "hu", "it", "jp", "kr", "kz", "mx", "ni", "pa", "pe", "pt", "ru", "sv", "tr", "tw", "uy", "ve", "vn",
    ];
    (host.contains('.') && !host.starts_with('.') && !host.contains('@') && known.contains(&tld.as_str())).then(|| format!("https://{q}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn best<'a>(q: &str, names: &[&'a str]) -> Option<&'a str> {
        names.iter().filter_map(|n| score(q, n).map(|s| (s, *n))).max_by_key(|x| x.0).map(|x| x.1)
    }
    #[test]
    fn chinese_readings_start_at_syllables_and_keep_latin_runs() {
        for (name, queries) in [
            ("微信", &["wx", "WeiXin", "wei xin"][..]),
            ("哔哩哔哩", &["bl", "blbl", "bili", "bilibili"]),
            ("AI 录音笔", &["lyb", "ailyb", "AI lu yin bi", "luyinbi"]),
            ("网易云音乐", &["wyy", "wangyiyun", "wyyyY", "wangyiyunyinyue"]),
            ("文件资源管理器", &["zyglq", "wjzyglq", "ziyuanguanliqi"]),
            ("5e对战平台", &["5edzpt", "dzpt", "5eduizhanpingtai"]),
            ("计算器", &["jsq", "jisuanqi"]),
            ("设置", &["sz", "shezhi"]),
            ("銀行", &["yh", "yinhang"]),
            ("重庆地图", &["chongqing", "cq"]),
            ("长沙", &["changsha", "cs"]),
            ("长安", &["changan", "ca"]),
            ("金融行业", &["hangye", "hy"]),
        ] {
            for &q in queries {
                assert!(pinyin(q)(name).is_some(), "{q} → {name}");
            }
        }
        for q in ["w", "ixin", "eix", "w-x", "wx.exe", "weixni", ""] {
            assert_eq!(pinyin(q)("微信"), None, "{q}");
        }
        assert_eq!(pinyin("ai")("AI 录音笔"), None);
        assert_eq!(pinyin("ai")("AI"), None);
    }
    #[test]
    fn settings_are_found_by_any_of_their_texts() {
        let row = ["Automatyczne ukrywanie", "Hide by itself", "Dotknij krawędzi"];
        assert!(["ukryw", "HIDE", "krawedzi hide", " "].iter().all(|q| mentions(q, &row)));
        assert!(!mentions("hide clock", &row));
        for (typed, text) in [("grösse", "Größe"), ("grosse", "Größe"), ("schliessen", "Fenster schließen"), ("größe", "Groesse, Grösse"), ("kich thuoc", "Ki\u{301}ch thu\u{31b}o\u{301}c")] {
            assert!(mentions(typed, &[text]), "{typed}");
        }
    }
    #[test]
    fn ranks() {
        let apps = ["Visual Studio Code", "Discord", "Disk Cleanup", "Microsoft Edge", "Settings", "Źródło", "Paint 3D", "Notepad++", "Steam"];
        assert_eq!(best("disc", &apps), Some("Discord"));
        assert_eq!(best("vsc", &apps), Some("Visual Studio Code"));
        assert_eq!(best("code", &apps), Some("Visual Studio Code"));
        assert_eq!(best("zrodlo", &apps), Some("Źródło"));
        assert_eq!(best("edge mic", &apps), Some("Microsoft Edge"));
        assert_eq!(best("dscrd", &apps), Some("Discord"));
        assert_eq!(best("qqq", &apps), None);
        assert_eq!(best("", &apps), None);
        assert!(score("steam", "Steam") > score("steam", "Steam Support Center"));
    }
    #[test]
    fn accents_need_not_be_typed() {
        for (typed, name) in
            [("priklad", "Příklad"), ("tazky", "Ťažký"), ("dabel", "Ďábel"), ("lubica", "Ľubica"), ("erzsebet furdo", "Erzsébet Fürdő"), ("stiri tari", "Știri Țări"), ("dorde", "Đorđe")]
        {
            assert!(score(typed, name).is_some(), "{typed}");
            assert_eq!(score(typed, name), score(name, name), "{typed}");
        }
    }
    #[test]
    fn letters_that_stand_for_two() {
        for (query, name) in [("strasse", "Hauptstraße"), ("straße", "Strasse"), ("aeroskobing", "Ærøskøbing"), ("coeur", "Cœur"), ("STRASSE", "STRAẞE")] {
            assert!(score(query, name).is_some_and(|s| s >= 260), "{query}");
        }
    }
    #[test]
    fn every_language_can_be_typed_plainly() {
        // Turkish, Vietnamese, Russian, Latvian, Lithuanian and Greek.
        for (typed, name) in [
            ("dogrulama", "Doğrulama"),
            ("isik", "Işık"),
            ("duvar kagidi", "Duvar kâğıdı"),
            ("istanbul", "İstanbul"),
            ("cai dat", "Cài đặt"),
            ("trinh duyet", "Trình duyệt"),
            ("dieu khien", "Điều khiển"),
            ("елка", "Ёлка"),
            ("isinajumtaustini", "Īsinājumtaustiņi"),
            ("irenginiu tvarkytuve", "Įrenginių tvarkytuvė"),
            ("ηχοσ", "Ήχος"),
            ("ρολοι", "Ρολόι"),
            ("الاعدادات", "الإعدادات"),
            ("نافذه", "نافذة"),
            ("مؤقت", "مُؤقّت"),
            ("پیشنمایش", "پيش\u{200c}نمايش"),
            ("ويندوز 11", "ویندوز ۱۱"),
        ] {
            assert!(score(typed, name).is_some(), "{typed}");
            assert_eq!(score(typed, name), score(name, name), "{typed}");
        }
        // All the vowels of Vietnamese, with every tone.
        for (plain, marked) in [('a', "àảãáạăằẳẵắặâầẩẫấậ"), ('e', "èẻẽéẹêềểễếệ"), ('i', "ìỉĩíị"), ('o', "òỏõóọôồổỗốộơờởỡớợ"), ('u', "ùủũúụưừửữứự"), ('y', "ỳỷỹýỵ")]
        {
            for c in marked.chars().chain(marked.to_uppercase().chars()) {
                assert_eq!(fold(c), plain, "{c}");
            }
        }
    }
    #[test]
    fn an_accent_can_be_a_character_of_its_own() {
        assert_eq!(score("Ca\u{300}i \u{111}a\u{323}\u{306}t", "Cài đặt"), score("Cài đặt", "Cài đặt"));
        assert_eq!(score("cafe", "Cafe\u{301}"), score("cafe", "Café"));
        assert_eq!(score("\u{300}", "Cài đặt"), None, "nothing but an accent");
    }
    #[test]
    fn a_slip_of_the_fingers_still_finds_it() {
        let apps = ["Google Chrome", "Discord", "Spotify", "Notepad", "Visual Studio Code"];
        // Two the wrong way round, a wrong one, one too many, one left out.
        for typed in ["chorme", "chrime", "chroome", "chome"] {
            assert_eq!(best(typed, &apps), Some("Google Chrome"), "{typed}");
        }
        assert_eq!(best("sptify", &apps), Some("Spotify"));
        assert_eq!(best("studoi", &apps), Some("Visual Studio Code"));
        // Typed right always wins, two slips are one too many, and short words are taken at their word.
        assert!(score("note", "Notepad") > score("nite", "Notepad"));
        assert_eq!((best("chorem", &apps), best("dsi", &apps), best("xhrome", &apps)), (None, None, None));
        assert_eq!((score_exact("chorme", "Google Chrome"), score_exact("chrome", "Google Chrome")), (None, score("chrome", "Google Chrome")));
    }
    #[test]
    fn explicit_urls_need_a_host_instead_of_a_minimum_length() {
        for q in ["http://pi", "HTTPS://nas", "http://x/a", "https://[::1]:8443/"] {
            assert_eq!(as_url(q).as_deref(), Some(q));
        }
        for q in ["http:///folder", "https://?query", "http://#anchor", "http://:8080", "https://user@/path"] {
            assert_eq!(as_url(q), None, "{q}");
        }
    }
    #[test]
    fn indexed_programs_keep_exact_file_and_registered_id_matching() {
        let key = AppKey::new("终端", r"C:\Tools\终端.Test.exe", "ExampleTerminal");
        let score = |q| AppQuery::new(q, None).literal(&key);
        assert_eq!(score("终端.Test"), Some(1000));
        assert_eq!(score("终端.TEST.exe"), Some(1000));
        assert_eq!(score("EXAMP"), Some(450));
        let shared = AppKey::new("Reader", r"C:\Tools\chrome_proxy.exe", "Google.Chrome!Reader");
        for q in ["google", "chrome", "chrome_proxy.exe", "tools"] {
            assert_eq!(AppQuery::new(q, None).literal(&shared), None);
        }
    }
    #[test]
    fn programs_go_by_their_files() {
        let cmd = r"C:\Windows\System32\cmd.exe";
        assert_eq!([program_score("cmd", cmd), program_score("CMD.EXE", cmd), program_score("cm", cmd)], [Some(1000), Some(1000), Some(290)]);
        assert_eq!(program_score("services.msc", r"C:\Windows\system32\services.msc"), Some(1000));
        for (q, target) in
            [("windows", cmd), ("md", cmd), ("c", cmd), ("żółw", cmd), ("update", r"C:\Chat\Update.exe"), ("chrome", r"C:\Chrome\chrome_proxy.exe"), ("notes", r"C:\notes.txt"), ("x", "")]
        {
            assert_eq!(program_score(q, target), None, "{q}");
        }
    }
    #[test]
    fn the_other_layout_has_the_same_keys() {
        for (en, ru) in [("ghbdtn!", "привет!"), (",kjryjn", "блокнот"), ("Discord", "Вшысщкв"), ("Yo 42", "Нщ 42"), ("`;", "ёж")] {
            assert_eq!(other_layout(ru).as_deref(), Some(en));
        }
        assert_eq!(other_layout(",kjryjn").as_deref(), Some("блокнот"));
        for q in ["x", "42", "app тест", "rust-lang.org", "https://example.com", "Łódź"] {
            assert_eq!(other_layout(q), None, "{q}");
        }
    }
    #[test]
    fn urls_and_shortcuts() {
        assert_eq!(as_url("github.com/x").as_deref(), Some("https://github.com/x"));
        assert_eq!(as_url("notes.txt"), None);
        for q in ["localhost", "LocalHost:3000/app", "127.0.0.1:8080", "192.168.1.1", "10.0.0.2/admin"] {
            assert_eq!(as_url(q), Some(format!("http://{q}")), "{q}");
        }
        assert_eq!(as_url("1.1.1.1").as_deref(), Some("https://1.1.1.1"));
        for q in ["1.2.3", "300.1.1.1", "192.168.1.1:x", "localhost.txt"] {
            assert_eq!(as_url(q), None, "{q}");
        }
        assert_eq!(as_url("hello world.com"), None);
        for q in ["GITHUB.COM", "example.com:8443/x", "example.com?q=a.b", "example.com#top"] {
            assert_eq!(as_url(q), Some(format!("https://{q}")));
        }
        assert_eq!(as_url("HTTPS://Example.com").as_deref(), Some("HTTPS://Example.com"));
        for q in ["ola@example.com", "example.com:x", "example.com:", "example.com:99999", "notes.txt?a.com", ".com:80", "https://"] {
            assert_eq!(as_url(q), None, "{q}");
        }
        assert_eq!(["en", "pl", "zh-tw"].map(|l| wikipedia(l, "a b")), ["en", "pl", "zh"].map(|l| format!("https://{l}.wikipedia.org/w/index.php?search=a%20b")));
        for q in ["sat.gob.mx", "mercadolibre.com.mx/ofertas", "rae.es", "allegro.cz", "www.gov.br"] {
            assert_eq!(as_url(q), Some(format!("https://{q}")));
        }
        for q in ["main.py", "run.sh", "README.md", "a.mxl"] {
            assert_eq!(as_url(q), None, "{q}");
        }
        assert_eq!(shortcut("yt lo fi").unwrap().1, "https://www.youtube.com/results?search_query=lo%20fi");
        assert_eq!(encode("zażółć"), "za%C5%BC%C3%B3%C5%82%C4%87");
    }
    #[test]
    fn shortcuts_accept_pasted_whitespace_and_full_width_spaces() {
        for q in ["yt\tlo fi", "yt\u{3000}lo fi", "yt\u{a0} lo fi"] {
            assert_eq!(shortcut(q), shortcut("yt lo fi"), "{q}");
        }
        assert_eq!(shortcut("yt\t "), None);
        assert_eq!(shortcut("ytlo fi"), None);
    }
}
