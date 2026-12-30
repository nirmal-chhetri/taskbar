#![windows_subsystem = "windows"]

mod app;
mod cli;
mod engine;
mod win;

fn main() {
    let code = app::run();
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    std::process::exit(code);
}
