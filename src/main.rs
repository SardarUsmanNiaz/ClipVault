// No console window next to the app.
#![windows_subsystem = "windows"]

mod app;

fn main() {
    // With its own history folder, ClipVault can run next to the normal one.
    let separate = std::env::var_os(app::DATA_VARIABLE).is_some();
    if !separate && clipvault::watcher::open_running_instance() {
        return;
    }
    if let Err(error) = app::run() {
        app::show_error(&format!("ClipVault could not start.\n\n{error}"));
        std::process::exit(1);
    }
}
