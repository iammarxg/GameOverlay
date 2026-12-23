#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    use gameoverlay::win::{access, background, deep, ipc, say_error};
    let mut args = std::env::args().skip(1);
    let arg = args.next();
    let result = match arg.as_deref() {
        Some("--settings") => gameoverlay::ui::run(),
        Some("--allow-frames") => access::grant(&args.next().unwrap_or_default()),
        Some("--sensors") => deep::serve(),
        Some("--sensors-on") => deep::turn_on(),
        Some("--sensors-off") => deep::turn_off(),
        Some("--quit") => {
            ipc::tell(ipc::QUIT);
            Ok(())
        }
        // Started a second time: show the settings of the one already running.
        _ if ipc::background().is_some() => {
            ipc::tell(ipc::OPEN_SETTINGS);
            Ok(())
        }
        a => background::run(a != Some("--background")),
    };
    if let Err(e) = result {
        say_error(&e);
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Only Windows works so far.");
}
