// No console window next to the app.
#![windows_subsystem = "windows"]

mod app;

use std::time::Duration;

use clipvault::watcher::running_copy;

fn main() {
    let running = running_copy(&app::copy_name());
    // The installer uses this before it updates or removes ClipVault, and reads
    // the exit code: 0 it stopped, 1 it is still running, 2 it wasn't running.
    if std::env::args().any(|argument| argument == "--quit") {
        let code = match running {
            Some(copy) if copy.quit(Duration::from_secs(10)) => 0,
            Some(_) => 1,
            None => 2,
        };
        std::process::exit(code);
    }
    if running.is_some_and(|copy| copy.open()) {
        return;
    }
    if let Err(error) = app::run() {
        app::show_error(&format!("ClipVault could not start.\n\n{error}"));
        std::process::exit(1);
    }
}
