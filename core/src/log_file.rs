//! Messages from the surface (connections, config problems) go to a log file next to the config
//! instead of a DAW console window. The editor shows its last lines.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const LOG_FILE: &str = "chaos-control.log";

/// The log is cut back to its newer half when it grows past this.
const MAX_SIZE: u64 = 256 * 1024;

/// The log file that belongs to a config file.
pub fn path_for(config_path: &Path) -> PathBuf {
    config_path.with_file_name(LOG_FILE)
}

/// Add a line, starting with the time (UTC).
pub fn append(path: &Path, msg: &str) {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_SIZE)
        && let Ok(text) = std::fs::read_to_string(path)
    {
        let half = text.len() / 2;
        let cut = text[half..].find('\n').map_or(text.len(), |i| half + i + 1);
        let _ = std::fs::write(path, &text[cut..]);
    }
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    for line in msg.lines() {
        let _ = writeln!(file, "{}  {line}", timestamp(secs));
    }
}

/// The last `n` lines of the log.
pub fn tail(path: &Path, n: usize) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.to_string()).collect()
}

/// "2026-12-21 06:05:12 UTC" for seconds since 1970.
fn timestamp(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC", rem / 3600, rem / 60 % 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps() {
        assert_eq!(timestamp(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(timestamp(1_798_000_000), "2026-12-23 04:26:40 UTC");
        assert_eq!(timestamp(951_782_400), "2000-02-29 00:00:00 UTC");
    }

    #[test]
    fn append_and_tail() {
        let path = std::env::temp_dir().join(format!("chaos-control-log-test-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        append(&path, "connected");
        append(&path, "config error:\nline 3");
        let lines = tail(&path, 2);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("  config error:"));
        assert!(lines[1].ends_with("  line 3"));
        let _ = std::fs::remove_file(&path);
    }
}
