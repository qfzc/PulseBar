use super::*;
use chrono::{DateTime, Datelike, NaiveTime, TimeZone, Utc};
use regex::Regex;
use std::{
    fs::File,
    io::{ErrorKind, Read, Write},
    os::fd::{AsRawFd, FromRawFd},
    ptr,
};

pub(super) async fn run(mut cmd: tokio::process::Command) -> Result<Reading> {
    let (mut master, mut slave) = (-1, -1);
    let mut size = libc::winsize {
        ws_row: 60,
        ws_col: 160,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    const PTY: &str = "pty_unavailable";
    // openpty initializes two owned fds on success. Only the slave goes to the child.
    let (mut tty, slave) = unsafe {
        if libc::openpty(
            &mut master,
            &mut slave,
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut size,
        ) != 0
        {
            return Err(PTY);
        }
        (File::from_raw_fd(master), File::from_raw_fd(slave))
    };
    unsafe {
        if libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC) < 0
            || libc::fcntl(slave.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) < 0
            || libc::fcntl(master, libc::F_SETFL, libc::O_NONBLOCK) < 0
        {
            return Err(PTY);
        }
    }
    cmd.stdin(slave.try_clone().map_err(|_| PTY)?)
        .stdout(slave.try_clone().map_err(|_| PTY)?)
        .stderr(slave);
    let _child = cli::Guard(cmd.spawn().map_err(|_| PTY)?);
    drop(cmd);
    let mut parser = vt100::Parser::new(60, 160, 0);
    let mut buf = [0u8; 16384];
    let mut sent = false;
    let mut total = 0;
    let mut changed = Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(40)).await;
        match tty.read(&mut buf) {
            Ok(0) => return Err("cli_closed"),
            Ok(n) => {
                total += n;
                if total > 524288 {
                    return Err("oversized_response");
                }
                if buf[..n].windows(4).any(|b| b == b"\x1b[6n") {
                    tty.write_all(b"\x1b[1;1R").map_err(|_| PTY)?
                }
                parser.process(&buf[..n]);
                changed = Instant::now();
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => (),
            Err(_) => return Err(PTY),
        }
        let screen = parser.screen().contents().to_lowercase();
        if screen.contains("permission required")
            || screen.contains("allow access")
            || screen.contains("trust")
            || screen.contains("security guide")
        {
            return Err("trust_required");
        }
        if screen.contains("please log in") || screen.contains("login method") {
            return Err("login_required");
        }
        if screen.contains("429") && screen.contains("error")
            || screen.contains("too many requests")
        {
            return Err("rate_limited");
        }
        if !sent
            && changed.elapsed() >= Duration::from_millis(200)
            && screen.contains("claude code v")
            && screen.lines().any(|l| matches!(l.trim(), "$" | ">" | "❯"))
        {
            tty.write_all(b"/usage\r").map_err(|_| PTY)?;
            sent = true;
            changed = Instant::now();
        } else if sent
            && (screen.contains("current session") || screen.contains("current week"))
            && changed.elapsed() >= Duration::from_millis(450)
        {
            return parse(&screen, now());
        }
    }
}
// The child requests UTC. Honor any explicit IANA zone instead, including DST.
fn reset(text: &str, at: i64) -> Option<i64> {
    let (date, zone) = text.split_once('(').unwrap_or((text, "UTC"));
    let tz = chrono_tz::TZ_VARIANTS.iter().find(|t| {
        t.name()
            .eq_ignore_ascii_case(zone.trim().trim_end_matches(')'))
    })?;
    let local = DateTime::<Utc>::from_timestamp(at, 0)?.with_timezone(tz);
    let date = date.trim().replace(',', " ").replace(" at ", " ");
    let mut words: Vec<_> = date.split_whitespace().collect();
    let mut time = words.pop()?.to_owned();
    if matches!(time.as_str(), "am" | "pm") {
        time = format!("{}{time}", words.pop()?)
    }
    if !time.contains(':') {
        time = time.replace("am", ":00am").replace("pm", ":00pm")
    }
    let clock = ["%I:%M%P", "%H:%M"]
        .iter()
        .find_map(|fmt| NaiveTime::parse_from_str(&time, fmt).ok())?;
    for days in 0..=8 {
        let day = local
            .date_naive()
            .checked_add_days(chrono::Days::new(days))?;
        let matches = match words.as_slice() {
            [] => days <= 1,
            [week] => day.weekday().to_string().eq_ignore_ascii_case(week),
            [month, d] => {
                day.format("%b").to_string().eq_ignore_ascii_case(month)
                    && day.day() == d.parse::<u32>().ok()?
            }
            _ => false,
        };
        if matches {
            let t = tz
                .from_local_datetime(&day.and_time(clock))
                .single()?
                .timestamp();
            if t > at {
                return Some(t);
            }
        }
    }
    None
}
fn parse(screen: &str, at: i64) -> Result<Reading> {
    let percent = Regex::new(r"\b([0-9]+(?:\.[0-9]+)?)\s*%\s*(used|remaining|left)\b").unwrap();
    let mut r = Reading::at("claude-usage", at);
    for section in screen.split("current ").skip(1) {
        let title = section.lines().next().unwrap_or("").trim();
        let body = section.split("extra usage").next().unwrap_or("");
        let Some(c) = percent.captures(body) else {
            continue;
        };
        let Ok(n) = c[1].parse::<f64>() else { continue };
        let t = body
            .split_once("resets")
            .and_then(|(_, s)| reset(s.lines().next()?, at));
        let Some(w) = Window::new(if &c[2] == "used" { n } else { 100. - n }, t, None, at) else {
            continue;
        };
        if matches!(title, "session" | "session (5h)" | "session (5 hours)") {
            r.five_hour = Some(w)
        } else if title == "week" || title == "week (all models)" {
            r.seven_day = Some(w)
        } else if let Some(key) = title
            .strip_prefix("week (")
            .and_then(|s| s.strip_suffix(')'))
            .and_then(tag)
        {
            r.additional.insert(format!("{key} 7d"), w);
        }
    }
    r.finish()
}

#[test]
fn used_remaining_and_local_dates() {
    let at = Utc
        .with_ymd_and_hms(2026, 12, 31, 22, 0, 0)
        .unwrap()
        .timestamp();
    let r=parse("current session\n25% remaining\nresets 8:30am (asia/shanghai)\ncurrent week (all models)\n0% used\nresets jan 1, 3pm (utc)\ncurrent week (sonnet)\n80% left",at).unwrap();
    let five = r.five_hour.unwrap();
    assert_eq!(five.used_percent, 75.);
    assert_eq!(five.resets_at, Some(at + 9000));
    assert_eq!(r.seven_day.unwrap().resets_at, Some(at + 17 * 3600));
    assert_eq!(r.additional["sonnet 7d"].remaining_percent, 80.);
    assert_eq!(reset("fri 15:00 (utc)", at), Some(at + 17 * 3600));
    assert_eq!(reset("11pm (invalid)", at), None);
    assert_eq!(
        parse("current session\nno usage data\nextra usage\n0% used", at),
        Err(EMPTY)
    );
}

#[test]
fn ignore_billing_and_session_summaries() {
    for text in [
        "current session cost\n12% used",
        "current session statistics\n20% used",
        "current week spending\n37% left",
        "extra usage\n10% used",
    ] {
        assert!(parse(text, now()).is_err());
    }
}
