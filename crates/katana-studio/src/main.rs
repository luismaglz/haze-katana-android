// Windows: a GUI exe opens no console window; CLI subcommands attach to the caller's console.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    haze::cli_main();
}
