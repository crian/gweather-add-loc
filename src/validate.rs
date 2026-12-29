//! Validation shared by the CLI and the GUI location form.

#[derive(Debug, PartialEq, Eq)]
pub enum InputError {
    EmptyName,
    NotANumber,
    NotFinite,
    LatitudeOutOfRange,
    LongitudeOutOfRange,
}

#[derive(Debug, PartialEq)]
pub struct ValidLocation {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub lat_text: String,
    pub lon_text: String,
}

pub fn parse_location(
    name: &str,
    lat_text: &str,
    lon_text: &str,
) -> Result<ValidLocation, InputError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(InputError::EmptyName);
    }
    // accept both "." and "," as decimal separator
    let lat_text = lat_text.trim().replace(',', ".");
    let lon_text = lon_text.trim().replace(',', ".");
    if !is_decimal(&lat_text) || !is_decimal(&lon_text) {
        return Err(InputError::NotANumber);
    }
    let lat = lat_text
        .parse::<f64>()
        .map_err(|_| InputError::NotANumber)?;
    let lon = lon_text
        .parse::<f64>()
        .map_err(|_| InputError::NotANumber)?;
    if !lat.is_finite() || !lon.is_finite() {
        return Err(InputError::NotFinite);
    }
    if !(-90.0..=90.0).contains(&lat) {
        return Err(InputError::LatitudeOutOfRange);
    }
    if !(-180.0..=180.0).contains(&lon) {
        return Err(InputError::LongitudeOutOfRange);
    }
    Ok(ValidLocation {
        name: name.to_string(),
        lat,
        lon,
        lat_text,
        lon_text,
    })
}

/// Plain decimal number, no exponent or leading `+`.
fn is_decimal(text: &str) -> bool {
    let rest = text.strip_prefix('-').unwrap_or(text);
    let (int, frac) = match rest.split_once('.') {
        Some((int, frac)) => (int, Some(frac)),
        None => (rest, None),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let int_ok = digits(int);
    let frac_ok = frac.is_none_or(digits);
    int_ok && frac_ok && !(int.is_empty() && frac.is_some_and(|f| f.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_comma_decimals_and_trims() {
        assert_eq!(
            parse_location("  Berlin  ", " 52,5200 ", "13,4050"),
            Ok(ValidLocation {
                name: "Berlin".into(),
                lat: 52.52,
                lon: 13.405,
                lat_text: "52.5200".into(),
                lon_text: "13.4050".into(),
            })
        );
    }

    #[test]
    fn rejects_empty_name() {
        assert_eq!(
            parse_location("   ", "52.52", "13.405"),
            Err(InputError::EmptyName)
        );
    }

    #[test]
    fn rejects_non_numeric_coordinates() {
        assert_eq!(
            parse_location("Berlin", "abc", "13.405"),
            Err(InputError::NotANumber)
        );
        assert_eq!(
            parse_location("Berlin", "52.52", "abc"),
            Err(InputError::NotANumber)
        );
    }

    #[test]
    fn accepts_plain_decimal_forms() {
        assert!(parse_location("a", "-0.5", ".5").is_ok());
        assert!(parse_location("a", "52.", "13").is_ok());
    }

    #[test]
    fn rejects_exponent_and_leading_plus() {
        assert_eq!(
            parse_location("Berlin", "5.2e1", "13.405"),
            Err(InputError::NotANumber)
        );
        assert_eq!(
            parse_location("Berlin", "+52.52", "13.405"),
            Err(InputError::NotANumber)
        );
    }

    #[test]
    fn rejects_non_numeric_words() {
        assert_eq!(
            parse_location("Berlin", "NaN", "13.405"),
            Err(InputError::NotANumber)
        );
        assert_eq!(
            parse_location("Berlin", "52.52", "inf"),
            Err(InputError::NotANumber)
        );
    }

    #[test]
    fn rejects_overflowing_decimal() {
        assert_eq!(
            parse_location("Berlin", &"9".repeat(400), "13.405"),
            Err(InputError::NotFinite)
        );
    }

    #[test]
    fn rejects_out_of_range_coordinates() {
        assert_eq!(
            parse_location("Berlin", "90.1", "13.405"),
            Err(InputError::LatitudeOutOfRange)
        );
        assert_eq!(
            parse_location("Berlin", "52.52", "-180.1"),
            Err(InputError::LongitudeOutOfRange)
        );
    }

    #[test]
    fn accepts_exact_bounds() {
        assert!(parse_location("South", "-90", "-180").is_ok());
        assert!(parse_location("North", "90", "180").is_ok());
    }
}
