#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod core;
mod platform;
mod ui;

use std::process::ExitCode;

#[derive(Debug, PartialEq, Eq)]
enum CliCommand {
    Run {
        browsers: Option<String>,
        start_minimized: bool,
    },
    EnableStartup,
    DisableStartup,
    Version,
    Help,
}

fn parse_cli<I, S>(args: I) -> Result<CliCommand, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter().skip(1);
    let mut browsers: Option<String> = None;
    let mut start_minimized = false;

    while let Some(arg) = iter.next() {
        match arg.as_ref() {
            "--version" | "-V" => return Ok(CliCommand::Version),
            "--help" | "-h" => return Ok(CliCommand::Help),
            "--enable-startup" => return Ok(CliCommand::EnableStartup),
            "--disable-startup" => return Ok(CliCommand::DisableStartup),
            "--minimized" | "--tray" => start_minimized = true,
            "--browsers" => {
                let Some(value) = iter.next() else {
                    return Err("Missing value after --browsers".to_string());
                };
                browsers = Some(value.as_ref().to_string());
            }
            unknown => {
                return Err(format!("Unknown argument: {unknown}"));
            }
        }
    }

    Ok(CliCommand::Run {
        browsers,
        start_minimized,
    })
}

fn main() -> ExitCode {
    match parse_cli(std::env::args()) {
        Ok(CliCommand::Version) => {
            println!("AutoHotkey-Browser {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(CliCommand::Help) => {
            println!(
                "AutoHotkey-Browser {} (Portable, Zero-Install)\n\n\
                 Usage:\n  AutoHotkey-Browser.exe [--minimized] [--browsers <csv>] [--enable-startup|--disable-startup] [--version] [--help]",
                env!("CARGO_PKG_VERSION")
            );
            ExitCode::SUCCESS
        }
        Ok(CliCommand::EnableStartup) => match platform::startup::set_startup_enabled(true) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        Ok(CliCommand::DisableStartup) => match platform::startup::set_startup_enabled(false) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        Ok(CliCommand::Run {
            browsers,
            start_minimized,
        }) => {
            let code = app::run(browsers.as_deref(), start_minimized);
            if code == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_run() {
        assert_eq!(
            parse_cli(["AutoHotkey-Browser.exe"]),
            Ok(CliCommand::Run {
                browsers: None,
                start_minimized: false
            })
        );
    }

    #[test]
    fn parses_minimized_and_browsers_override() {
        assert_eq!(
            parse_cli(["app.exe", "--minimized", "--browsers", "firefox,zen.exe"]),
            Ok(CliCommand::Run {
                browsers: Some("firefox,zen.exe".to_string()),
                start_minimized: true
            })
        );
    }

    #[test]
    fn rejects_missing_browsers_value() {
        assert!(parse_cli(["app.exe", "--browsers"]).is_err());
    }
}
