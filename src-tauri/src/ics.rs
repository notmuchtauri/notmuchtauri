//! Calendar invitations (iCalendar, RFC 5545 / iTIP, RFC 5546).
//!
//! `parse_invitation` reads the first VEVENT of a `text/calendar` part for the
//! invitation card; `build_reply` writes the `METHOD:REPLY` sent back to the
//! organizer when the user accepts, tentatively accepts or declines.

use serde::Serialize;

/// One content line: `NAME;PARAM=V;PARAM2="V":value`.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
    /// The unfolded line as received, reused verbatim in replies.
    pub raw: String,
}

impl Property {
    pub fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

/// Undoes line folding (CRLF or LF followed by a space or tab).
pub fn unfold(ics: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in ics.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match line.chars().next() {
            Some(' ') | Some('\t') if !lines.is_empty() => lines.last_mut().unwrap().push_str(&line[1..]),
            _ if line.is_empty() => {}
            _ => lines.push(line.to_string()),
        }
    }
    lines
}

/// Splits on `sep` outside double quotes.
fn split_unquoted(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut start = 0;
    for (i, c) in s.char_indices() {
        match c {
            '"' => quoted = !quoted,
            c if c == sep && !quoted => {
                parts.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

pub fn parse_line(line: &str) -> Option<Property> {
    // The value starts at the first ':' outside a quoted parameter.
    let mut quoted = false;
    let colon = line.char_indices().find(|&(_, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        c == ':' && !quoted
    })?.0;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut items = split_unquoted(head, ';').into_iter();
    let name = items.next()?.trim().to_ascii_uppercase();
    if name.is_empty() {
        return None;
    }
    let params = items
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.trim().to_ascii_uppercase(), v.trim().trim_matches('"').to_string()))
        })
        .collect();
    Some(Property { name, params, value: value.to_string(), raw: line.to_string() })
}

/// TEXT values: `\n`, `\,`, `\;`, `\\`.
pub fn unescape_text(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape_text(v: &str) -> String {
    v.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

fn mailto(v: &str) -> String {
    let v = v.trim();
    v.strip_prefix("mailto:").or_else(|| v.strip_prefix("MAILTO:")).unwrap_or(v).to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub email: String,
    pub name: Option<String>,
    /// NEEDS-ACTION, ACCEPTED, TENTATIVE, DECLINED… (attendees only).
    pub partstat: Option<String>,
}

/// A date or date-time as written in the file, for display in local time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IcsTime {
    /// `2026-12-18` or `2026-12-18T16:00:00`.
    pub local: String,
    pub all_day: bool,
    /// Ends with `Z` in the file.
    pub utc: bool,
    /// IANA or Windows zone name from `TZID`; absent means floating or UTC.
    pub tzid: Option<String>,
}

fn parse_time(p: &Property) -> Option<IcsTime> {
    let v = p.value.trim();
    let all_day = p.param("VALUE").map(|t| t.eq_ignore_ascii_case("DATE")).unwrap_or(false) || v.len() == 8;
    let digits = |s: &str| s.len() >= 8 && s[..8].chars().all(|c| c.is_ascii_digit());
    if !digits(v) {
        return None;
    }
    let date = format!("{}-{}-{}", &v[0..4], &v[4..6], &v[6..8]);
    if all_day {
        return Some(IcsTime { local: date, all_day: true, utc: false, tzid: None });
    }
    let t = v.get(9..15).filter(|t| t.chars().all(|c| c.is_ascii_digit()))?;
    Some(IcsTime {
        local: format!("{}T{}:{}:{}", date, &t[0..2], &t[2..4], &t[4..6]),
        all_day: false,
        utc: v.ends_with('Z'),
        tzid: p.param("TZID").map(str::to_string),
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Invitation {
    /// REQUEST, CANCEL, REPLY… (iTIP).
    pub method: String,
    pub uid: String,
    pub summary: String,
    pub location: Option<String>,
    pub description: Option<String>,
    pub start: Option<IcsTime>,
    pub end: Option<IcsTime>,
    pub organizer: Option<Person>,
    pub attendees: Vec<Person>,
    pub recurring: bool,
    pub sequence: u32,
    pub status: Option<String>,
}

fn person(p: &Property) -> Person {
    Person {
        email: mailto(&p.value),
        name: p.param("CN").map(str::to_string).filter(|n| !n.is_empty()),
        partstat: p.param("PARTSTAT").map(|s| s.to_ascii_uppercase()),
    }
}

/// Properties of the first VEVENT (excluding nested components such as VALARM).
fn first_vevent(lines: &[String]) -> Vec<Property> {
    let mut props = Vec::new();
    let mut depth_in_event: Option<usize> = None;
    let mut depth = 0usize;
    for line in lines {
        let Some(p) = parse_line(line) else { continue };
        match p.name.as_str() {
            "BEGIN" => {
                depth += 1;
                if depth_in_event.is_none() && p.value.eq_ignore_ascii_case("VEVENT") {
                    depth_in_event = Some(depth);
                }
            }
            "END" => {
                if depth_in_event == Some(depth) {
                    return props;
                }
                depth = depth.saturating_sub(1);
            }
            _ if depth_in_event == Some(depth) => props.push(p),
            _ => {}
        }
    }
    props
}

pub fn parse_invitation(ics: &str) -> Option<Invitation> {
    let lines = unfold(ics);
    let method = lines
        .iter()
        .filter_map(|l| parse_line(l))
        .find(|p| p.name == "METHOD")
        .map(|p| p.value.trim().to_ascii_uppercase())
        .unwrap_or_else(|| "PUBLISH".to_string());
    let props = first_vevent(&lines);
    let get = |name: &str| props.iter().find(|p| p.name == name);
    let uid = get("UID")?.value.trim().to_string();
    let text = |name: &str| get(name).map(|p| unescape_text(&p.value)).filter(|s| !s.trim().is_empty());
    Some(Invitation {
        method,
        uid,
        summary: text("SUMMARY").unwrap_or_else(|| "(sans titre)".to_string()),
        location: text("LOCATION"),
        description: text("DESCRIPTION"),
        start: get("DTSTART").and_then(parse_time),
        end: get("DTEND").and_then(parse_time),
        organizer: get("ORGANIZER").map(person),
        attendees: props.iter().filter(|p| p.name == "ATTENDEE").map(person).collect(),
        recurring: get("RRULE").is_some(),
        sequence: get("SEQUENCE").and_then(|p| p.value.trim().parse().ok()).unwrap_or(0),
        status: get("STATUS").map(|p| p.value.trim().to_ascii_uppercase()),
    })
}

/// Folds a content line at 75 octets (RFC 5545 §3.1), on character boundaries.
pub(crate) fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut len = 0;
    for c in line.chars() {
        let w = c.len_utf8();
        if len + w > 75 {
            out.push_str("\r\n ");
            len = 1;
        }
        out.push(c);
        len += w;
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PartStat {
    Accepted,
    Tentative,
    Declined,
}

impl PartStat {
    pub fn as_ics(self) -> &'static str {
        match self {
            PartStat::Accepted => "ACCEPTED",
            PartStat::Tentative => "TENTATIVE",
            PartStat::Declined => "DECLINED",
        }
    }
    /// Subject prefix, as Zimbra and Outlook write it in French.
    pub fn label(self) -> &'static str {
        match self {
            PartStat::Accepted => "Accepté",
            PartStat::Tentative => "Provisoire",
            PartStat::Declined => "Refusé",
        }
    }
    pub fn tag(self) -> &'static str {
        match self {
            PartStat::Accepted => "invitation-accepted",
            PartStat::Tentative => "invitation-tentative",
            PartStat::Declined => "invitation-declined",
        }
    }
}

/// The attendee answering: the invitation's ATTENDEE matching one of the user's
/// addresses, else the user's first address (invited through a list or alias).
pub fn pick_attendee(inv: &Invitation, own: &[String]) -> Option<String> {
    inv.attendees
        .iter()
        .find(|a| own.iter().any(|o| o.eq_ignore_ascii_case(&a.email)))
        .map(|a| a.email.clone())
        .or_else(|| own.first().cloned())
}

/// iTIP REPLY: same UID, SEQUENCE, RECURRENCE-ID, DTSTART/DTEND, ORGANIZER and
/// time zones as the request, with one ATTENDEE carrying the answer.
pub fn build_reply(
    request_ics: &str,
    attendee_email: &str,
    attendee_name: Option<&str>,
    partstat: PartStat,
    dtstamp_utc: &str,
) -> Result<String, String> {
    let lines = unfold(request_ics);
    let inv = parse_invitation(request_ics).ok_or("Invitation illisible (pas de VEVENT avec UID)")?;
    if inv.method != "REQUEST" {
        return Err(format!("Ce n'est pas une invitation (METHOD:{})", inv.method));
    }
    let props = first_vevent(&lines);
    let verbatim = |name: &str| props.iter().find(|p| p.name == name).map(|p| p.raw.clone());

    // VTIMEZONE blocks, copied as-is so TZID references stay valid.
    let mut timezones = Vec::new();
    let mut in_tz = false;
    for line in &lines {
        let upper = line.to_ascii_uppercase();
        if upper == "BEGIN:VTIMEZONE" {
            in_tz = true;
        }
        if in_tz {
            timezones.push(line.clone());
        }
        if upper == "END:VTIMEZONE" {
            in_tz = false;
        }
    }

    let mut attendee = format!("ATTENDEE;PARTSTAT={}", partstat.as_ics());
    if let Some(name) = attendee_name.filter(|n| !n.is_empty()) {
        attendee.push_str(&format!(";CN=\"{}\"", name.replace('"', "'")));
    }
    attendee.push_str(&format!(":mailto:{attendee_email}"));

    let mut out: Vec<String> = vec![
        "BEGIN:VCALENDAR".into(),
        "PRODID:-//NotmuchTauri//MUA//FR".into(),
        "VERSION:2.0".into(),
        "METHOD:REPLY".into(),
    ];
    out.extend(timezones);
    out.push("BEGIN:VEVENT".into());
    out.push(format!("UID:{}", inv.uid));
    for name in ["RECURRENCE-ID", "DTSTART", "DTEND", "DURATION", "ORGANIZER"] {
        out.extend(verbatim(name));
    }
    out.push(format!("SEQUENCE:{}", inv.sequence));
    out.push(format!("SUMMARY:{}", escape_text(&inv.summary)));
    out.push(format!("DTSTAMP:{dtstamp_utc}"));
    out.push(attendee);
    out.push("END:VEVENT".into());
    out.push("END:VCALENDAR".into());
    Ok(out.iter().map(|l| fold(l)).collect::<Vec<_>>().join("\r\n") + "\r\n")
}

/// `YYYYMMDDTHHMMSSZ` for a Unix time (civil-from-days, H. Hinnant).
pub fn utc_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{:04}{:02}{:02}T{:02}{:02}{:02}Z", y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Event of the "Transformer en Rendez-vous" dialog. Dates are UTC ISO-8601
/// strings (`Date.toISOString()`), e.g. `2026-12-22T13:00:00.000Z`.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewEvent {
    pub summary: String,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub description: String,
    pub start: String,
    pub end: String,
}

/// `2026-12-22T13:00:00.000Z` (seconds and fraction optional) → `20261222T130000Z`.
pub fn iso_to_utc_stamp(iso: &str) -> Option<String> {
    let s = iso.trim().strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let time = time.split('.').next()?;
    let d: Vec<&str> = date.split('-').collect();
    let t: Vec<&str> = time.split(':').collect();
    let digits = |v: &str, n: usize| v.len() == n && v.bytes().all(|b| b.is_ascii_digit());
    let ok = d.len() == 3
        && digits(d[0], 4)
        && digits(d[1], 2)
        && digits(d[2], 2)
        && (t.len() == 2 || t.len() == 3)
        && t.iter().all(|v| digits(v, 2));
    if !ok {
        return None;
    }
    let (mo, day, h, mi) = (d[1].parse::<u32>().ok()?, d[2].parse::<u32>().ok()?, t[0].parse::<u32>().ok()?, t[1].parse::<u32>().ok()?);
    let sec = t.get(2).map_or(Some(0), |v| v.parse::<u32>().ok())?;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&day) || h > 23 || mi > 59 || sec > 59 {
        return None;
    }
    Some(format!("{}{}{}T{}{}{:02}Z", d[0], d[1], d[2], t[0], t[1], sec))
}

/// iTIP REQUEST for a new event (RFC 5545): TEXT values escaped, CRLF line
/// endings, lines folded at 75 octets, empty LOCATION left out, organizer set.
pub fn build_request(event: &NewEvent, organizer: &str, uid: &str, dtstamp_utc: &str) -> Result<String, String> {
    let start = iso_to_utc_stamp(&event.start).ok_or_else(|| format!("Date de début invalide : {}", event.start))?;
    let end = iso_to_utc_stamp(&event.end).ok_or_else(|| format!("Date de fin invalide : {}", event.end))?;
    if end <= start {
        return Err("La fin de l'événement doit être après le début.".into());
    }
    let summary = event.summary.trim();
    if summary.is_empty() {
        return Err("L'événement n'a pas de titre.".into());
    }
    let mut out: Vec<String> = vec![
        "BEGIN:VCALENDAR".into(),
        "VERSION:2.0".into(),
        "PRODID:-//NotmuchTauri//MUA//FR".into(),
        "CALSCALE:GREGORIAN".into(),
        "METHOD:REQUEST".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{uid}"),
        format!("DTSTAMP:{dtstamp_utc}"),
        format!("DTSTART:{start}"),
        format!("DTEND:{end}"),
        format!("SUMMARY:{}", escape_text(summary)),
    ];
    if let Some(location) = event.location.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        out.push(format!("LOCATION:{}", escape_text(location)));
    }
    if !event.description.trim().is_empty() {
        out.push(format!("DESCRIPTION:{}", escape_text(&event.description)));
    }
    out.push(format!("ORGANIZER:mailto:{}", mailto(organizer)));
    out.extend(["STATUS:CONFIRMED".into(), "SEQUENCE:0".into(), "END:VEVENT".into(), "END:VCALENDAR".into()]);
    Ok(out.iter().map(|l| fold(l)).collect::<Vec<_>>().join("\r\n") + "\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQUEST: &str = "BEGIN:VCALENDAR\r\nPRODID:Zimbra-Calendar-Provider\r\nVERSION:2.0\r\nMETHOD:REQUEST\r\n\
BEGIN:VTIMEZONE\r\nTZID:Europe/Paris\r\nBEGIN:STANDARD\r\nDTSTART:16010101T030000\r\nTZOFFSETTO:+0100\r\nTZOFFSETFROM:+0200\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n\
BEGIN:VEVENT\r\nUID:abc-123\r\nSUMMARY:R\u{e9}union\\, projet\\; suivi\r\nLOCATION:Salle B\r\n\
ATTENDEE;CN=Bob;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:bob@example.org\r\n\
ATTENDEE;CN=\"Me, Myself\";PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:Me@Example.org\r\n\
ORGANIZER;CN=Alice:mailto:alice@example.org\r\n\
DTSTART;TZID=\"Europe/Paris\":20261218T160000\r\nDTEND;TZID=\"Europe/Paris\":20261218T164500\r\n\
STATUS:CONFIRMED\r\nSEQUENCE:3\r\nDESCRIPTION:Ordre du jour :\\n- point 1\\n- point 2 avec une ligne tr\u{e8}s longue\r\n  qui continue\r\n\
BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Rappel\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn event(summary: &str, location: Option<&str>, description: &str) -> NewEvent {
        NewEvent {
            summary: summary.into(),
            location: location.map(Into::into),
            description: description.into(),
            start: "2026-12-22T13:00:00.000Z".into(),
            end: "2026-12-22T14:30:00.000Z".into(),
        }
    }

    #[test]
    fn iso_dates_become_utc_stamps() {
        assert_eq!(iso_to_utc_stamp("2026-12-22T13:00:00.000Z").as_deref(), Some("20261222T130000Z"));
        assert_eq!(iso_to_utc_stamp("2026-12-22T13:05Z").as_deref(), Some("20261222T130500Z"));
        for bad in ["2026-12-22T13:00:00", "2026-13-22T13:00Z", "2026-12-22 13:00Z", "x", "2026-12-22T25:00Z", "2026-12-22T13:00:00\r\nX:Y.000Z"] {
            assert_eq!(iso_to_utc_stamp(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn request_escapes_text_and_round_trips() {
        let ev = event("Réunion, projet; suivi \\ v2", Some("Salle B, 2e étage"), "Ordre du jour :\r\n- point 1\n- point 2");
        let ics = build_request(&ev, "mailto:me@example.org", "u1@notmuchtauri", "20261218T090000Z").unwrap();
        assert!(ics.contains("SUMMARY:Réunion\\, projet\\; suivi \\\\ v2\r\n"), "{ics}");
        assert!(ics.contains("LOCATION:Salle B\\, 2e étage\r\n"), "{ics}");
        assert!(ics.contains("ORGANIZER:mailto:me@example.org\r\n"), "{ics}");
        assert!(ics.contains("DTSTART:20261222T130000Z\r\nDTEND:20261222T143000Z\r\n"), "{ics}");
        let inv = parse_invitation(&ics).unwrap();
        assert_eq!(inv.method, "REQUEST");
        assert_eq!(inv.uid, "u1@notmuchtauri");
        assert_eq!(inv.summary, "Réunion, projet; suivi \\ v2");
        assert_eq!(inv.location.as_deref(), Some("Salle B, 2e étage"));
        assert_eq!(inv.description.as_deref(), Some("Ordre du jour :\n- point 1\n- point 2"));
        assert_eq!(inv.organizer.unwrap().email, "me@example.org");
    }

    #[test]
    fn request_uses_crlf_and_folds_at_75_octets() {
        let long = "é".repeat(30) + &"🙂".repeat(20) + &"x".repeat(100);
        let ics = build_request(&event(&long, None, &long), "me@example.org", "u2", "20261218T090000Z").unwrap();
        assert!(ics.ends_with("END:VCALENDAR\r\n"));
        assert!(!ics.replace("\r\n", "").contains('\n'), "bare LF in {ics:?}");
        for line in ics.split("\r\n") {
            assert!(line.len() <= 75, "{} octets: {line}", line.len());
        }
        assert_eq!(parse_invitation(&ics).unwrap().summary, long);
    }

    #[test]
    fn request_leaves_out_empty_location_and_rejects_bad_events() {
        let ics = build_request(&event("Point", Some("  "), ""), "me@example.org", "u3", "20261218T090000Z").unwrap();
        assert!(!ics.contains("LOCATION"), "{ics}");
        assert!(!ics.contains("DESCRIPTION"), "{ics}");

        let mut ev = event("Point", None, "");
        ev.end = ev.start.clone();
        assert!(build_request(&ev, "me@example.org", "u", "x").unwrap_err().contains("après le début"));
        ev.end = "demain".into();
        assert!(build_request(&ev, "me@example.org", "u", "x").unwrap_err().contains("fin invalide"));
        assert!(build_request(&event("  ", None, ""), "me@example.org", "u", "x").is_err());
    }

    #[test]
    fn parses_request_with_timezone_quotes_escapes_and_folding() {
        let inv = parse_invitation(REQUEST).unwrap();
        assert_eq!(inv.method, "REQUEST");
        assert_eq!(inv.uid, "abc-123");
        assert_eq!(inv.summary, "Réunion, projet; suivi");
        assert_eq!(inv.location.as_deref(), Some("Salle B"));
        // Folded continuation joined; the VALARM description is not the event's.
        assert_eq!(
            inv.description.as_deref(),
            Some("Ordre du jour :\n- point 1\n- point 2 avec une ligne très longue qui continue")
        );
        let start = inv.start.unwrap();
        assert_eq!(start.local, "2026-12-18T16:00:00");
        assert_eq!(start.tzid.as_deref(), Some("Europe/Paris"));
        assert!(!start.all_day && !start.utc);
        assert_eq!(inv.organizer.unwrap().name.as_deref(), Some("Alice"));
        assert_eq!(inv.attendees.len(), 2);
        assert_eq!(inv.attendees[1].name.as_deref(), Some("Me, Myself"));
        assert_eq!(inv.attendees[1].partstat.as_deref(), Some("NEEDS-ACTION"));
        assert_eq!(inv.sequence, 3);
        assert!(!inv.recurring);
    }

    #[test]
    fn utc_stamp_formats_unix_time() {
        assert_eq!(utc_stamp(0), "19700101T000000Z");
        assert_eq!(utc_stamp(951_782_400), "20000229T000000Z"); // leap day
        assert_eq!(utc_stamp(1_797_419_578), "20261216T111258Z");
    }

    #[test]
    fn parses_all_day_utc_and_cancel() {
        let ics = "BEGIN:VCALENDAR\nMETHOD:CANCEL\nBEGIN:VEVENT\nUID:x\nDTSTART;VALUE=DATE:20270105\nDTEND;VALUE=DATE:20270106\nRRULE:FREQ=WEEKLY\nEND:VEVENT\nEND:VCALENDAR\n";
        let inv = parse_invitation(ics).unwrap();
        assert_eq!(inv.method, "CANCEL");
        assert_eq!(inv.summary, "(sans titre)");
        let s = inv.start.unwrap();
        assert!(s.all_day);
        assert_eq!(s.local, "2027-01-05");
        assert!(inv.recurring);

        let utc = "BEGIN:VEVENT\nUID:y\nDTSTART:20261218T150000Z\nEND:VEVENT\n";
        let t = parse_invitation(utc).unwrap();
        assert_eq!(t.method, "PUBLISH");
        let s = t.start.unwrap();
        assert!(s.utc && s.tzid.is_none());
        assert_eq!(s.local, "2026-12-18T15:00:00");

        assert!(parse_invitation("BEGIN:VEVENT\nSUMMARY:no uid\nEND:VEVENT\n").is_none());
    }

    #[test]
    fn picks_matching_attendee_case_insensitively_else_first_own_address() {
        let inv = parse_invitation(REQUEST).unwrap();
        let own = vec!["other@example.org".to_string(), "me@example.org".to_string()];
        assert_eq!(pick_attendee(&inv, &own).as_deref(), Some("Me@Example.org"));
        let alias_only = vec!["alias@example.org".to_string()];
        assert_eq!(pick_attendee(&inv, &alias_only).as_deref(), Some("alias@example.org"));
        assert_eq!(pick_attendee(&inv, &[]), None);
    }

    #[test]
    fn reply_keeps_identity_fields_and_answers_for_one_attendee() {
        let reply = build_reply(REQUEST, "Me@Example.org", Some("Me \"Myself\""), PartStat::Tentative, "20261216T120000Z").unwrap();
        assert!(reply.ends_with("END:VCALENDAR\r\n"));
        assert!(reply.lines().all(|l| l.trim_end_matches('\r').len() <= 75), "{reply}");
        let back = parse_invitation(&reply).unwrap();
        assert_eq!(back.method, "REPLY");
        assert_eq!(back.uid, "abc-123");
        assert_eq!(back.sequence, 3);
        assert_eq!(back.summary, "Réunion, projet; suivi");
        assert_eq!(back.organizer.unwrap().email, "alice@example.org");
        assert_eq!(back.start.unwrap().tzid.as_deref(), Some("Europe/Paris"));
        assert_eq!(
            back.attendees,
            vec![Person { email: "Me@Example.org".into(), name: Some("Me 'Myself'".into()), partstat: Some("TENTATIVE".into()) }]
        );
        assert!(reply.contains("BEGIN:VTIMEZONE\r\nTZID:Europe/Paris\r\n"));
        assert!(reply.contains("DTSTAMP:20261216T120000Z"));
        assert!(!reply.contains("VALARM") && !reply.contains("Bob"));

        let cancel = REQUEST.replace("METHOD:REQUEST", "METHOD:CANCEL");
        assert!(build_reply(&cancel, "me@example.org", None, PartStat::Accepted, "x").is_err());
    }
}
