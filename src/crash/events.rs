//! System events for Crash Watch. `WinEvent` is the common record (provider / id /
//! time / data). On Windows it comes from the Event Log (wevtapi): a channel is queried
//! for a time window and the rendered event XML is parsed. Linux (journal) and macOS
//! (diagnostic reports) fill the same record from their own readers.

#[cfg(windows)]
use windows::core::HSTRING;
#[cfg(windows)]
use windows::Win32::System::EventLog::{
    EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EvtQueryForwardDirection, EvtRender, EvtRenderEventXml, EVT_HANDLE,
};

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct WinEvent {
    pub channel: String,
    pub provider: String,
    pub id: u32,
    pub time_ms: i64,
    pub level: u8,
    /// (name, value) in document order; name is empty for positional data.
    pub data: Vec<(String, String)>,
}

impl WinEvent {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.data.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn pos(&self, i: usize) -> Option<&str> {
        self.data.get(i).map(|(_, v)| v.as_str())
    }

    /// Named value, falling back to a positional one (older event formats).
    pub fn field(&self, name: &str, pos: usize) -> Option<&str> {
        self.get(name).or_else(|| if self.data.iter().all(|(n, _)| n.is_empty()) { self.pos(pos) } else { None })
    }
}

#[cfg(windows)]
fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
        .unwrap_or_else(|| "1970-01-01T00:00:00.000Z".into())
}

#[cfg(windows)]
/// All events of `channel` (e.g. "System", "Application") created in [since, until].
pub fn query(channel: &str, since_ms: i64, until_ms: Option<i64>) -> Vec<WinEvent> {
    let mut cond = format!("@SystemTime>='{}'", iso(since_ms));
    if let Some(u) = until_ms {
        cond.push_str(&format!(" and @SystemTime<='{}'", iso(u)));
    }
    let xpath = format!("*[System[TimeCreated[{}]]]", cond);
    let mut out = Vec::new();
    let ch = HSTRING::from(channel);
    let q = HSTRING::from(xpath);
    let Ok(h) = (unsafe { EvtQuery(None, &ch, &q, EvtQueryChannelPath.0 | EvtQueryForwardDirection.0) }) else {
        return out;
    };
    'outer: loop {
        let mut handles = [0isize; 64];
        let mut returned = 0u32;
        if unsafe { EvtNext(h, &mut handles, 2000, 0, &mut returned) }.is_err() || returned == 0 {
            break;
        }
        for &raw in &handles[..returned as usize] {
            let e = EVT_HANDLE(raw);
            if let Some(xml) = render_xml(e) {
                if let Some(ev) = parse(channel, &xml) {
                    out.push(ev);
                }
            }
            unsafe {
                let _ = EvtClose(e);
            }
            if out.len() >= 5000 {
                break 'outer;
            }
        }
    }
    unsafe {
        let _ = EvtClose(h);
    }
    out
}

#[cfg(windows)]
fn render_xml(e: EVT_HANDLE) -> Option<String> {
    let mut used = 0u32;
    let mut props = 0u32;
    unsafe {
        let _ = EvtRender(None, e, EvtRenderEventXml.0, 0, None, &mut used, &mut props);
    }
    if used == 0 {
        return None;
    }
    let mut buf = vec![0u16; (used as usize) / 2 + 2];
    let size = (buf.len() * 2) as u32;
    unsafe { EvtRender(None, e, EvtRenderEventXml.0, size, Some(buf.as_mut_ptr() as *mut _), &mut used, &mut props) }.ok()?;
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

#[cfg(windows)]
fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(windows)]
/// Value of `attr` on the first `<tag ...>` element.
fn attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let start = xml.find(&format!("<{}", tag))?;
    let end = start + xml[start..].find('>')?;
    let el = &xml[start..end];
    let key = format!("{}=", attr);
    let i = el.find(&key)? + key.len();
    let quote = el[i..].chars().next()?;
    let rest = &el[i + 1..];
    let j = rest.find(quote)?;
    Some(unescape(&rest[..j]))
}

#[cfg(windows)]
fn text(xml: &str, tag: &str) -> Option<String> {
    let open = xml.find(&format!("<{}", tag))?;
    let gt = open + xml[open..].find('>')?;
    if xml[..gt].ends_with('/') {
        return Some(String::new());
    }
    let close = gt + xml[gt..].find(&format!("</{}>", tag))?;
    Some(unescape(&xml[gt + 1..close]))
}

#[cfg(windows)]
fn parse(channel: &str, xml: &str) -> Option<WinEvent> {
    let provider = attr(xml, "Provider", "Name").unwrap_or_default();
    let id: u32 = text(xml, "EventID")?.trim().parse().ok()?;
    let time = attr(xml, "TimeCreated", "SystemTime")?;
    let time_ms = chrono::DateTime::parse_from_rfc3339(&time).ok()?.timestamp_millis();
    let level = text(xml, "Level").and_then(|l| l.trim().parse().ok()).unwrap_or(4);
    let mut data = Vec::new();
    let body = match (xml.find("<EventData"), xml.find("<UserData")) {
        (Some(i), _) => &xml[i..],
        (None, Some(i)) => &xml[i..],
        _ => "",
    };
    let mut rest = body;
    while let Some(i) = rest.find("<Data") {
        let after = &rest[i + 5..];
        // Skip <DataXyz> look-alikes.
        if !(after.starts_with(' ') || after.starts_with('>') || after.starts_with('/')) {
            rest = after;
            continue;
        }
        let gt = match after.find('>') {
            Some(g) => g,
            None => break,
        };
        let head = &after[..gt];
        let name = attr(&format!("<Data{}>", head), "Data", "Name").unwrap_or_default();
        if head.ends_with('/') {
            data.push((name, String::new()));
            rest = &after[gt + 1..];
            continue;
        }
        let body = &after[gt + 1..];
        let end = body.find("</Data>").unwrap_or(body.len());
        data.push((name, unescape(body[..end].trim())));
        rest = &body[end.min(body.len())..];
    }
    Some(WinEvent { channel: channel.to_string(), provider, id, time_ms, level, data })
}
