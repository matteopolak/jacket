//! Byte sizes as people write them: `5 GiB`, `500 MB`, `0`.

/// The units [`parse`] accepts, lowercased, with their size in bytes. Decimal units are powers of
/// 1000 and binary units powers of 1024, as their names say.
const UNITS: [(&str, u64); 9] = [
    ("b", 1),
    ("kb", 1000),
    ("mb", 1000 * 1000),
    ("gb", 1000 * 1000 * 1000),
    ("tb", 1000 * 1000 * 1000 * 1000),
    ("kib", 1 << 10),
    ("mib", 1 << 20),
    ("gib", 1 << 30),
    ("tib", 1 << 40),
];

/// Reads a size: a number, optionally with a fraction, then an optional unit (`B`, `KB`, `MB`,
/// `GB`, `TB`, `KiB`, `MiB`, `GiB`, `TiB`, any case). A number alone is bytes.
///
/// ```
/// use jacket_output::size::parse;
///
/// assert_eq!(parse("5 GiB"), Ok(5 << 30));
/// assert_eq!(parse("1.5kb"), Ok(1500));
/// assert_eq!(parse("0"), Ok(0));
/// assert!(parse("5 G").is_err());
/// ```
pub fn parse(text: &str) -> Result<u64, String> {
    let text = text.trim();
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let unit = unit.trim().to_ascii_lowercase();
    let bad = || {
        format!(
            "`{text}` is not a size\nhelp: write a number and a unit, such as `5 GiB` or `500 MB`; `0` turns the limit off"
        )
    };
    let scale = if unit.is_empty() {
        1
    } else {
        UNITS
            .iter()
            .find(|(name, _)| *name == unit)
            .map(|(_, scale)| *scale)
            .ok_or_else(bad)?
    };
    let value: f64 = number.parse().map_err(|_| bad())?;

    if !value.is_finite() || value < 0.0 {
        return Err(bad());
    }

    Ok((value * scale as f64).round() as u64)
}

/// A size for people: the largest binary unit that keeps the number at least 1, one decimal.
///
/// ```
/// assert_eq!(jacket_output::size::show(1536), "1.5 KiB");
/// assert_eq!(jacket_output::size::show(12), "12 B");
/// ```
pub fn show(bytes: u64) -> String {
    const NAMES: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];

    if bytes < 1024 {
        return format!("{bytes} B");
    }

    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;

    while value >= 1024.0 && unit + 1 < NAMES.len() {
        value /= 1024.0;
        unit += 1;
    }

    format!("{value:.1} {}", NAMES[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_both_unit_families() {
        assert_eq!(parse("5 GiB"), Ok(5 << 30));
        assert_eq!(parse("5GB"), Ok(5_000_000_000));
        assert_eq!(parse("  12 b "), Ok(12));
        assert_eq!(parse("2048"), Ok(2048));
        assert_eq!(parse("0.5 MiB"), Ok(512 * 1024));
        assert!(parse("").is_err());
        assert!(parse("GiB").is_err());
        assert!(parse("-1 GiB").is_err());
        assert!(parse("5 gigs").is_err());
    }

    #[test]
    fn shown_sizes_pick_the_unit() {
        assert_eq!(show(0), "0 B");
        assert_eq!(show(5 << 30), "5.0 GiB");
        assert_eq!(show(3 << 20), "3.0 MiB");
    }
}
