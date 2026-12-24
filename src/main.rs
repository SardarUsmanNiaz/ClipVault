// No console window next to the app.
#![windows_subsystem = "windows"]

mod app;

use pastejay::watcher::running_copy;

fn main() {
    // The installer uses this before it updates or removes Pastejay, and reads
    // the exit code: 0 it stopped, 1 it is still running, 2 it wasn't running.
    if std::env::args().any(|argument| argument == "--quit") {
        let running: Vec<_> = [app::copy_name(), app::old_copy_name()]
            .iter()
            .filter_map(|name| running_copy(name))
            .collect();
        std::process::exit(if running.is_empty() {
            2
        } else if running.iter().all(|copy| copy.quit(app::PATIENCE)) {
            0
        } else {
            1
        });
    }
    if running_copy(&app::copy_name()).is_some_and(|copy| copy.open()) {
        return;
    }
    if let Err(error) = app::run() {
        app::show_error(&format!("Pastejay could not start.\n\n{error}"));
        std::process::exit(1);
    }
}
