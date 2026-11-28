use std::backtrace::Backtrace;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::App;

use crate::app_state;

const LAST_SEEN_KEY: &str = "crashes.last_seen";
const REPORT_PREFIX: &str = "crash-";
const REPORT_SUFFIX: &str = ".txt";

pub fn write_report(message: &str) {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or_default();
    let report = format!(
        "Strata {}\nOS: {} {}\nTime (unix): {seconds}\nThread: {}\n\n{message}\n\nBacktrace:\n{}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::current().name().unwrap_or("unnamed"),
        Backtrace::force_capture(),
    );
    let dir = paths::crashes_dir();
    if std::fs::create_dir_all(&dir).is_ok() {
        std::fs::write(dir.join(format!("{REPORT_PREFIX}{seconds:020}{REPORT_SUFFIX}")), report).ok();
    }
}

fn newest_report() -> Option<PathBuf> {
    std::fs::read_dir(paths::crashes_dir())
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| is_report_name(path))
        .max()
}

fn is_report_name(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(REPORT_PREFIX) && name.ends_with(REPORT_SUFFIX))
}

fn report_name(path: &std::path::Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn unseen_report(cx: &App) -> Option<PathBuf> {
    let newest = newest_report()?;
    let last_seen = app_state::load_value(cx, LAST_SEEN_KEY).unwrap_or_default();
    (report_name(&newest) > last_seen).then_some(newest)
}

pub fn mark_seen(path: &std::path::Path, cx: &App) {
    app_state::save_value(cx, LAST_SEEN_KEY, report_name(path));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_report_files() {
        assert!(is_report_name(std::path::Path::new("/tmp/crash-00000000001700000000.txt")));
        assert!(!is_report_name(std::path::Path::new("/tmp/strata.log")));
        assert!(report_name(std::path::Path::new("/a/crash-00000000000000000002.txt")) > "crash-00000000000000000001.txt".to_string());
    }
}
