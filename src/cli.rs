//! Command line mode: add a location without starting the GUI.

use crate::store::Store;
use gtk::glib::ExitCode;

const USAGE: &str = "\
Usage: gweather-add-loc [--no-restart] \"Location Name\" LATITUDE LONGITUDE
Example: gweather-add-loc \"Berlin\" 52.5200 13.4050

Coordinates are decimal degrees, latitude first. \".\" and \",\" both work as
decimal separator.

The new location is put at the top of the list, which GNOME Shell uses as the
current location.

Options:
  --no-restart   do not restart GNOME Weather after adding the location
  -h, --help     show this help";

#[derive(Debug, PartialEq)]
struct AddArgs {
    name: String,
    lat: f64,
    lon: f64,
    lat_text: String,
    lon_text: String,
    restart: bool,
}

#[derive(Debug, PartialEq)]
enum Command {
    Help,
    Add(AddArgs),
}

#[derive(Debug, PartialEq)]
enum ArgError {
    Usage,
    Invalid(String),
}

pub fn run() -> ExitCode {
    let result = collect_args(std::env::args_os().skip(1)).and_then(|args| parse_args(&args));
    match result {
        Ok(Command::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Command::Add(args)) => add(args),
        Err(ArgError::Usage) => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
        Err(ArgError::Invalid(message)) => {
            eprintln!("Error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn collect_args<I>(raw: I) -> Result<Vec<String>, ArgError>
where
    I: IntoIterator<Item = std::ffi::OsString>,
{
    raw.into_iter()
        .map(|arg| {
            arg.into_string().map_err(|bad| {
                ArgError::Invalid(format!(
                    "argument is not valid UTF-8: {}.",
                    bad.to_string_lossy()
                ))
            })
        })
        .collect()
}

fn add(args: AddArgs) -> ExitCode {
    let store = Store::new();
    let result = store.update_entries(|entries| {
        let mut updated = entries.to_vec();
        updated.insert(0, Store::build_entry(&args.name, args.lat, args.lon));
        Ok(updated)
    });
    if let Err(e) = result {
        eprintln!("Error: {e}");
        return ExitCode::FAILURE;
    }
    println!(
        "Successfully added '{}' ({}, {}) to GNOME Weather!",
        args.name, args.lat_text, args.lon_text
    );
    if args.restart {
        println!("Restarting GNOME Weather...");
        store.restart_weather();
    }
    ExitCode::SUCCESS
}

/// Only --no-restart and -h/--help are options; everything else is positional
/// (negative coordinates like -33.8688 must not be mistaken for options).
fn parse_args(args: &[String]) -> Result<Command, ArgError> {
    let mut restart = true;
    let mut positional = Vec::new();
    let mut options_done = false;
    for arg in args {
        let arg = arg.as_str();
        if !options_done {
            match arg {
                "--" => {
                    options_done = true;
                    continue;
                }
                "-h" | "--help" => return Ok(Command::Help),
                "--no-restart" => {
                    restart = false;
                    continue;
                }
                _ => {}
            }
        }
        positional.push(arg);
    }
    if positional.len() != 3 {
        return Err(ArgError::Usage);
    }

    let name = positional[0];
    let lat_text = positional[1].replace(',', ".");
    let lon_text = positional[2].replace(',', ".");

    if name.trim().is_empty() {
        return Err(ArgError::Invalid(
            "the location name must not be empty.".to_string(),
        ));
    }
    let (Some(lat), Some(lon)) = (parse_coord(&lat_text), parse_coord(&lon_text)) else {
        return Err(ArgError::Invalid(
            "latitude and longitude must be numbers (e.g. 52.5200 13.4050).".to_string(),
        ));
    };
    if !(-90.0..=90.0).contains(&lat) {
        return Err(ArgError::Invalid(
            "latitude must be between -90 and 90 (latitude comes first).".to_string(),
        ));
    }
    if !(-180.0..=180.0).contains(&lon) {
        return Err(ArgError::Invalid(
            "longitude must be between -180 and 180.".to_string(),
        ));
    }

    Ok(Command::Add(AddArgs {
        name: name.to_string(),
        lat,
        lon,
        lat_text,
        lon_text,
        restart,
    }))
}

fn parse_coord(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_valid_args() {
        assert_eq!(
            parse_args(&args(&["Berlin", "52.5200", "13.4050"])),
            Ok(Command::Add(AddArgs {
                name: "Berlin".into(),
                lat: 52.52,
                lon: 13.405,
                lat_text: "52.5200".into(),
                lon_text: "13.4050".into(),
                restart: true,
            }))
        );
    }

    #[test]
    fn accepts_comma_decimals() {
        assert_eq!(
            parse_args(&args(&["Berlin", "52,5200", "13,4050"])),
            Ok(Command::Add(AddArgs {
                name: "Berlin".into(),
                lat: 52.52,
                lon: 13.405,
                lat_text: "52.5200".into(),
                lon_text: "13.4050".into(),
                restart: true,
            }))
        );
    }

    #[test]
    fn accepts_no_restart() {
        let parsed = parse_args(&args(&["--no-restart", "Berlin", "52.52", "13.405"]));
        assert_eq!(
            parsed,
            Ok(Command::Add(AddArgs {
                name: "Berlin".into(),
                lat: 52.52,
                lon: 13.405,
                lat_text: "52.52".into(),
                lon_text: "13.405".into(),
                restart: false,
            }))
        );
    }

    #[test]
    fn treats_negative_coordinates_as_positional() {
        assert_eq!(
            parse_args(&args(&["Sydney", "-33.8688", "151.2093"])),
            Ok(Command::Add(AddArgs {
                name: "Sydney".into(),
                lat: -33.8688,
                lon: 151.2093,
                lat_text: "-33.8688".into(),
                lon_text: "151.2093".into(),
                restart: true,
            }))
        );
    }

    #[test]
    fn prints_help() {
        assert_eq!(parse_args(&args(&["-h"])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["--help"])), Ok(Command::Help));
        assert_eq!(
            parse_args(&args(&["Berlin", "--help", "52.52", "13.405"])),
            Ok(Command::Help)
        );
    }

    #[test]
    fn rejects_wrong_arg_count() {
        assert_eq!(parse_args(&args(&[])), Err(ArgError::Usage));
        assert_eq!(
            parse_args(&args(&["Berlin", "52.52"])),
            Err(ArgError::Usage)
        );
        assert_eq!(
            parse_args(&args(&["Berlin", "52.52", "13.405", "extra"])),
            Err(ArgError::Usage)
        );
    }

    #[test]
    fn rejects_whitespace_only_name() {
        assert_eq!(
            parse_args(&args(&["   ", "52.52", "13.405"])),
            Err(ArgError::Invalid(
                "the location name must not be empty.".to_string()
            ))
        );
    }

    #[test]
    fn rejects_non_numeric_coordinates() {
        let expected = Err(ArgError::Invalid(
            "latitude and longitude must be numbers (e.g. 52.5200 13.4050).".to_string(),
        ));
        assert_eq!(parse_args(&args(&["Berlin", "abc", "13.405"])), expected);
        assert_eq!(parse_args(&args(&["Berlin", "52.52", "abc"])), expected);
        assert_eq!(parse_args(&args(&["Berlin", "inf", "13.405"])), expected);
    }

    #[test]
    fn rejects_latitude_out_of_range() {
        let expected = Err(ArgError::Invalid(
            "latitude must be between -90 and 90 (latitude comes first).".to_string(),
        ));
        assert_eq!(parse_args(&args(&["Berlin", "90.1", "13.405"])), expected);
        assert_eq!(parse_args(&args(&["Berlin", "-90.1", "13.405"])), expected);
    }

    #[test]
    fn rejects_longitude_out_of_range() {
        let expected = Err(ArgError::Invalid(
            "longitude must be between -180 and 180.".to_string(),
        ));
        assert_eq!(parse_args(&args(&["Berlin", "52.52", "180.1"])), expected);
        assert_eq!(parse_args(&args(&["Berlin", "52.52", "-180.1"])), expected);
    }

    #[test]
    fn accepts_exact_coordinate_bounds() {
        assert_eq!(
            parse_args(&args(&["South", "-90", "-180"])),
            Ok(Command::Add(AddArgs {
                name: "South".into(),
                lat: -90.0,
                lon: -180.0,
                lat_text: "-90".into(),
                lon_text: "-180".into(),
                restart: true,
            }))
        );
        assert_eq!(
            parse_args(&args(&["North", "90", "180"])),
            Ok(Command::Add(AddArgs {
                name: "North".into(),
                lat: 90.0,
                lon: 180.0,
                lat_text: "90".into(),
                lon_text: "180".into(),
                restart: true,
            }))
        );
    }

    #[test]
    fn rejects_nan_and_infinite_coordinates() {
        let expected = Err(ArgError::Invalid(
            "latitude and longitude must be numbers (e.g. 52.5200 13.4050).".to_string(),
        ));
        assert_eq!(parse_args(&args(&["Berlin", "NaN", "13.405"])), expected);
        assert_eq!(parse_args(&args(&["Berlin", "-inf", "13.405"])), expected);
        assert_eq!(parse_args(&args(&["Berlin", "52.52", "NaN"])), expected);
        assert_eq!(parse_args(&args(&["Berlin", "52.52", "inf"])), expected);
    }

    #[test]
    fn accepts_no_restart_after_positionals() {
        assert_eq!(
            parse_args(&args(&["Berlin", "52.52", "13.405", "--no-restart"])),
            Ok(Command::Add(AddArgs {
                name: "Berlin".into(),
                lat: 52.52,
                lon: 13.405,
                lat_text: "52.52".into(),
                lon_text: "13.405".into(),
                restart: false,
            }))
        );
    }

    #[test]
    fn double_dash_ends_option_parsing() {
        assert_eq!(
            parse_args(&args(&["--", "-x", "52.52", "13.405"])),
            Ok(Command::Add(AddArgs {
                name: "-x".into(),
                lat: 52.52,
                lon: 13.405,
                lat_text: "52.52".into(),
                lon_text: "13.405".into(),
                restart: true,
            }))
        );
        assert_eq!(
            parse_args(&args(&["--", "--help", "52.52", "13.405"])),
            Ok(Command::Add(AddArgs {
                name: "--help".into(),
                lat: 52.52,
                lon: 13.405,
                lat_text: "52.52".into(),
                lon_text: "13.405".into(),
                restart: true,
            }))
        );
        assert_eq!(
            parse_args(&args(&["--", "--no-restart", "52.52", "13.405"])),
            Ok(Command::Add(AddArgs {
                name: "--no-restart".into(),
                lat: 52.52,
                lon: 13.405,
                lat_text: "52.52".into(),
                lon_text: "13.405".into(),
                restart: true,
            }))
        );
        assert_eq!(
            parse_args(&args(&["--no-restart", "--", "-x", "52.52", "13.405"])),
            Ok(Command::Add(AddArgs {
                name: "-x".into(),
                lat: 52.52,
                lon: 13.405,
                lat_text: "52.52".into(),
                lon_text: "13.405".into(),
                restart: false,
            }))
        );
    }

    #[test]
    fn rejects_non_utf8_argument() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let raw = vec![
            OsString::from("Berlin"),
            OsString::from_vec(vec![0xff]),
            OsString::from("13.405"),
        ];
        assert!(matches!(
            collect_args(raw),
            Err(ArgError::Invalid(message)) if message.contains("UTF-8")
        ));
    }
}
