// SPDX-License-Identifier: GPL-3.0-only
//! iCalendar text (RFC 5545): content lines, components, TEXT escaping, line folding and
//! durations (IcsParser.kt, IcsEvent.kt). Used both for what Evolution Data Server stores and for
//! .ics files. Reading is bounded: files come from other apps.

/// One content line: NAME;PARAM=value:VALUE. Names and parameter names are upper case; the value
/// is kept as written (escaped), so a component can be written back unchanged.
#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
}

impl Prop {
    pub fn new(name: &str, value: impl Into<String>) -> Prop {
        Prop { name: name.to_string(), params: vec![], value: value.into() }
    }
    pub fn with(mut self, k: &str, v: &str) -> Prop {
        self.params.push((k.to_string(), v.to_string()));
        self
    }
    pub fn param(&self, k: &str) -> Option<&str> {
        self.params.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
    pub fn text(&self) -> String {
        unescape(&self.value)
    }
    fn write(&self, out: &mut String) {
        let mut line = self.name.clone();
        for (k, v) in &self.params {
            line.push(';');
            line.push_str(k);
            line.push('=');
            if v.contains([':', ';', ',']) && !v.starts_with('"') {
                line.push('"');
                line.push_str(&v.replace('"', ""));
                line.push('"');
            } else {
                line.push_str(v);
            }
        }
        line.push(':');
        line.push_str(&self.value);
        fold(&line, out);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Component {
    pub name: String,
    pub props: Vec<Prop>,
    pub children: Vec<Component>,
}

impl Component {
    pub fn new(name: &str) -> Component {
        Component { name: name.to_string(), ..Default::default() }
    }
    pub fn first(&self, name: &str) -> Option<&Prop> {
        self.props.iter().find(|p| p.name == name)
    }
    pub fn value(&self, name: &str) -> Option<&str> {
        self.first(name).map(|p| p.value.as_str())
    }
    pub fn text(&self, name: &str) -> Option<String> {
        self.first(name).map(|p| p.text())
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Prop> + 'a {
        self.props.iter().filter(move |p| p.name == name)
    }
    pub fn remove(&mut self, name: &str) {
        self.props.retain(|p| p.name != name);
    }
    /// Replaces every [p.name] property with [p] (at the place of the first one).
    pub fn set(&mut self, p: Prop) {
        if let Some(i) = self.props.iter().position(|x| x.name == p.name) {
            self.props.retain(|x| x.name != p.name);
            self.props.insert(i.min(self.props.len()), p);
        } else {
            self.props.push(p);
        }
    }
    pub fn set_text(&mut self, name: &str, value: &str) {
        if value.is_empty() {
            self.remove(name);
        } else {
            self.set(Prop::new(name, escape(value)));
        }
    }
    pub fn write(&self, out: &mut String) {
        fold(&format!("BEGIN:{}", self.name), out);
        for p in &self.props {
            p.write(out);
        }
        for c in &self.children {
            c.write(out);
        }
        fold(&format!("END:{}", self.name), out);
    }
    pub fn to_ical(&self) -> String {
        let mut s = String::new();
        self.write(&mut s);
        s
    }
}

/// Bounds for reading files from other apps (IcsLimits).
pub mod limits {
    pub const MAX_BYTES: usize = 8 * 1024 * 1024;
    pub const MAX_EVENTS: usize = 5_000;
    pub const MAX_LINE: usize = 256 * 1024;
    pub const MAX_DEPTH: usize = 8;
    pub const MAX_PROPS: usize = 500;
    pub const MAX_PARAMS: usize = 20;
    pub const MAX_TIMEZONES: usize = 200;
    pub const MAX_OBSERVANCES: usize = 50;
    pub const MAX_REMINDERS: usize = 5;
    pub const MAX_EXDATES: usize = 1_000;
    pub const MAX_OVERRIDES: usize = 500;
    pub const MAX_TITLE: usize = 500;
    pub const MAX_LOCATION: usize = 500;
    pub const MAX_DESCRIPTION: usize = 10_000;
    pub const MAX_UID: usize = 255;
    pub const MAX_RRULE: usize = 500;
    pub const MAX_REMINDER_MINUTES: i64 = 60 * 24 * 60;
}

/// Every logical (unfolded) line; continuation lines start with a space or a tab. Over-long lines
/// are dropped.
pub fn unfold(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut have = false;
    let mut overflow = false;
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if raw.starts_with([' ', '\t']) {
            if have && !overflow {
                if cur.len() + raw.len() > limits::MAX_LINE {
                    overflow = true;
                } else {
                    cur.push_str(&raw[1..]);
                }
            }
            continue;
        }
        if have && !overflow {
            out.push(std::mem::take(&mut cur));
        }
        cur.clear();
        have = false;
        overflow = false;
        if raw.is_empty() {
            continue;
        }
        have = true;
        if raw.len() > limits::MAX_LINE {
            overflow = true;
        } else {
            cur.push_str(raw);
        }
    }
    if have && !overflow {
        out.push(cur);
    }
    out
}

/// Splits a content line into name, parameters and value; None if it isn't one.
pub fn parse_line(line: &str) -> Option<Prop> {
    let b = line.as_bytes();
    let n = b.len();
    let mut i = 0;
    while i < n && b[i] != b';' && b[i] != b':' {
        i += 1;
    }
    if i >= n || i == 0 {
        return None;
    }
    // "item1.X-ABLABEL": the group prefix isn't part of the name.
    let raw_name = line[..i].trim();
    let name = raw_name.rsplit('.').next().unwrap_or(raw_name).to_uppercase();
    let mut params: Vec<(String, String)> = vec![];
    while i < n && b[i] == b';' {
        i += 1;
        let ks = i;
        while i < n && b[i] != b'=' && b[i] != b';' && b[i] != b':' {
            i += 1;
        }
        let key = line[ks..i].trim().to_uppercase();
        let mut value = String::new();
        if i < n && b[i] == b'=' {
            i += 1;
            while i < n && b[i] != b';' && b[i] != b':' {
                if b[i] == b'"' {
                    i += 1;
                    let qs = i;
                    while i < n && b[i] != b'"' {
                        i += 1;
                    }
                    value.push_str(&line[qs..i]);
                    if i < n {
                        i += 1;
                    }
                } else {
                    let cs = i;
                    while i < n && b[i] != b';' && b[i] != b':' && b[i] != b'"' {
                        i += 1;
                    }
                    value.push_str(&line[cs..i]);
                }
            }
        }
        if !key.is_empty() && params.len() < limits::MAX_PARAMS && !params.iter().any(|(k, _)| *k == key) {
            params.push((key, value));
        }
    }
    if i >= n || b[i] != b':' {
        return None;
    }
    Some(Prop { name, params, value: line[i + 1..].to_string() })
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum ParseError {
    TooBig,
    NotICalendar,
}

/// Parsed components (the top level ones, usually one VCALENDAR) and whether events were left out
/// because the file had more than allowed.
pub struct Tree {
    pub roots: Vec<Component>,
    pub truncated: bool,
}

/// Reads components. With [strict] (files from other apps), the first line must be
/// BEGIN:VCALENDAR, only the components DateCtrl uses are kept and the limits apply.
pub fn parse(text: &str, strict: bool) -> Result<Tree, ParseError> {
    if strict && text.len() > limits::MAX_BYTES {
        return Err(ParseError::TooBig);
    }
    let keep = |parent: &str, name: &str| -> bool {
        if !strict {
            return true;
        }
        match parent {
            "" => name == "VCALENDAR",
            "VCALENDAR" => name == "VEVENT" || name == "VTIMEZONE",
            "VEVENT" => name == "VALARM",
            "VTIMEZONE" => name == "STANDARD" || name == "DAYLIGHT",
            _ => false,
        }
    };
    let mut roots: Vec<Component> = vec![];
    let mut stack: Vec<Component> = vec![];
    let mut skip = 0usize;
    let mut seen_first = false;
    let mut events = 0;
    let mut timezones = 0;
    let mut truncated = false;
    for (idx, raw) in unfold(text).into_iter().enumerate() {
        let line = if idx == 0 { raw.trim_start_matches('\u{feff}').trim_start().to_string() } else { raw };
        if !seen_first {
            if line.trim().is_empty() {
                continue;
            }
            seen_first = true;
            if strict && !line.trim_end().eq_ignore_ascii_case("BEGIN:VCALENDAR") {
                return Err(ParseError::NotICalendar);
            }
        }
        let t = line.trim_end();
        let upper_start = t.get(..6).map(|s| s.eq_ignore_ascii_case("BEGIN:")).unwrap_or(false);
        let upper_end = t.get(..4).map(|s| s.eq_ignore_ascii_case("END:")).unwrap_or(false);
        if upper_start {
            let name = t[6..].trim().to_uppercase();
            if skip > 0 {
                skip += 1;
                if skip > 1000 {
                    return Err(ParseError::NotICalendar);
                }
                continue;
            }
            let parent = stack.last().map(|c| c.name.clone()).unwrap_or_default();
            let over = strict
                && match name.as_str() {
                    "VEVENT" => events >= limits::MAX_EVENTS,
                    "VTIMEZONE" => timezones >= limits::MAX_TIMEZONES,
                    "STANDARD" | "DAYLIGHT" => stack.last().map(|c| c.children.len()).unwrap_or(0) >= limits::MAX_OBSERVANCES,
                    "VALARM" => stack.last().map(|c| c.children.len()).unwrap_or(0) >= limits::MAX_REMINDERS * 4,
                    _ => false,
                };
            if !keep(&parent, &name) || stack.len() >= limits::MAX_DEPTH || over {
                if name == "VEVENT" && over {
                    truncated = true;
                }
                skip = 1;
                continue;
            }
            if name == "VEVENT" {
                events += 1;
            }
            if name == "VTIMEZONE" {
                timezones += 1;
            }
            stack.push(Component::new(&name));
        } else if upper_end {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let name = t[4..].trim().to_uppercase();
            // Close up to the matching BEGIN (a file with a missing END still reads).
            if let Some(at) = stack.iter().rposition(|c| c.name == name) {
                while stack.len() > at {
                    let c = stack.pop().unwrap();
                    match stack.last_mut() {
                        Some(p) => p.children.push(c),
                        None => roots.push(c),
                    }
                }
            }
        } else if skip == 0 {
            let Some(comp) = stack.last_mut() else { continue };
            if strict && comp.props.len() >= limits::MAX_PROPS {
                continue;
            }
            if let Some(p) = parse_line(&line) {
                comp.props.push(p);
            }
        }
    }
    // Unclosed components at the end still count.
    while let Some(c) = stack.pop() {
        match stack.last_mut() {
            Some(p) => p.children.push(c),
            None => roots.push(c),
        }
    }
    if strict && !seen_first {
        return Err(ParseError::NotICalendar);
    }
    Ok(Tree { roots, truncated })
}

/// One component from its text (what EDS hands out: a VEVENT or VTIMEZONE on its own).
pub fn parse_one(text: &str) -> Option<Component> {
    parse(text, false).ok()?.roots.into_iter().next()
}

// ---------- TEXT ----------

/// Escapes backslash, semicolon, comma and line breaks; drops other control characters.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\r' => {
                out.push_str("\\n");
                if it.peek() == Some(&'\n') {
                    it.next();
                }
            }
            '\n' => out.push_str("\\n"),
            '\t' => out.push('\t'),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Undoes [escape]: "\n" and "\N" become line breaks, "\\", "\;" and "\," the character itself.
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(n) => out.push(n),
                None => out.push('\\'),
            }
        } else if !((c as u32) < 0x20 && c != '\n' && c != '\t') && c != '\u{7f}' {
            out.push(c);
        }
    }
    out
}

/// Folds one content line at 75 octets of UTF-8, never inside a character; CRLF line ends.
pub fn fold(line: &str, out: &mut String) {
    let mut octets = 0;
    for c in line.chars() {
        let n = c.len_utf8();
        if octets + n > 75 {
            out.push_str("\r\n ");
            octets = 1;
        }
        out.push(c);
        octets += n;
    }
    out.push_str("\r\n");
}

// ---------- DURATION ----------

/// "PT1H30M", "-P1D", "P2W", "P3600S" in milliseconds; None if unreadable.
pub fn parse_duration(s: &str) -> Option<i64> {
    let v = s.trim().to_uppercase();
    let (neg, rest) = match v.as_bytes().first()? {
        b'-' => (true, &v[1..]),
        b'+' => (false, &v[1..]),
        _ => (false, &v[..]),
    };
    let rest = rest.strip_prefix('P')?;
    let mut secs: i64 = 0;
    let mut num = String::new();
    let mut in_time = false;
    let mut any = false;
    for c in rest.chars() {
        match c {
            '0'..='9' => {
                if num.len() >= 12 {
                    return None;
                }
                num.push(c)
            }
            'T' => {
                if !num.is_empty() || in_time {
                    return None;
                }
                in_time = true;
            }
            'W' | 'D' | 'H' | 'M' | 'S' => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                any = true;
                secs += n * match (c, in_time) {
                    ('W', false) => 7 * 86_400,
                    ('D', false) => 86_400,
                    ('H', true) => 3_600,
                    ('M', true) => 60,
                    ('S', _) => 1,
                    _ => return None,
                };
            }
            _ => return None,
        }
    }
    if !num.is_empty() || !any {
        return None;
    }
    Some(if neg { -secs * 1000 } else { secs * 1000 })
}

/// "P2D" for whole days, otherwise "PT1H30M". Never negative.
pub fn format_duration(ms: i64) -> String {
    let total = (ms / 1000).max(0);
    if total == 0 {
        return "PT0S".into();
    }
    if total % 86_400 == 0 {
        return format!("P{}D", total / 86_400);
    }
    let days = total / 86_400;
    let (h, m, s) = ((total % 86_400) / 3600, (total % 3600) / 60, total % 60);
    let mut o = String::from("P");
    if days > 0 {
        o.push_str(&format!("{days}D"));
    }
    o.push('T');
    if h > 0 {
        o.push_str(&format!("{h}H"));
    }
    if m > 0 {
        o.push_str(&format!("{m}M"));
    }
    if s > 0 {
        o.push_str(&format!("{s}S"));
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text() {
        assert_eq!(escape("a,b;c\\d\ne"), "a\\,b\\;c\\\\d\\ne");
        assert_eq!(unescape("a\\,b\\;c\\\\d\\ne\\Nf"), "a,b;c\\d\ne\nf");
        let mut s = String::new();
        fold(&"é".repeat(60), &mut s);
        assert!(s.split("\r\n").all(|l| l.len() <= 75));
        assert_eq!(unfold(&s).concat(), "é".repeat(60));
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("PT1H30M"), Some(5_400_000));
        assert_eq!(parse_duration("-P1D"), Some(-86_400_000));
        assert_eq!(parse_duration("P2W"), Some(1_209_600_000));
        assert_eq!(parse_duration("P3600S"), Some(3_600_000));
        assert_eq!(parse_duration("P"), None);
        assert_eq!(parse_duration("PT"), None);
        assert_eq!(format_duration(5_400_000), "PT1H30M");
        assert_eq!(format_duration(2 * 86_400_000), "P2D");
    }

    #[test]
    fn lines() {
        let p = parse_line("DTSTART;TZID=\"Europe/Brussels\";VALUE=DATE-TIME:20261113T090000").unwrap();
        assert_eq!(p.name, "DTSTART");
        assert_eq!(p.param("TZID"), Some("Europe/Brussels"));
        assert_eq!(p.value, "20261113T090000");
        assert!(parse("BEGIN:VEVENT\r\nEND:VEVENT", true).is_err());
        let t = parse("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:x\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n", true).unwrap();
        assert_eq!(t.roots[0].children[0].text("SUMMARY").unwrap(), "x");
    }
}
