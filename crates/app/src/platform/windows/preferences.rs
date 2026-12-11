//! What Mirilla remembers between runs: a small text file in `%APPDATA%\Mirilla`.

use std::path::PathBuf;

use mirilla_core::Rect;

fn region_file() -> Option<PathBuf> {
    let app_data = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(app_data).join("Mirilla").join("last-region"))
}

pub fn last_region() -> Option<Rect> {
    parse_region(&std::fs::read_to_string(region_file()?).ok()?)
}

pub fn set_last_region(region: Rect) {
    let Some(path) = region_file() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text = format!(
        "{} {} {} {}\n",
        region.x, region.y, region.width, region.height
    );
    let _ = std::fs::write(path, text);
}

/// "x y width height", in display-local points.
fn parse_region(text: &str) -> Option<Rect> {
    let values: Vec<f64> = text
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [x, y, width, height] = values[..] else {
        return None;
    };
    // The file can be edited by hand: don't trust it.
    let sane = values.iter().all(|v| v.is_finite()) && width > 0.0 && height > 0.0;
    sane.then(|| Rect::new(x, y, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_saved_region() {
        assert_eq!(
            parse_region("10 20.5 300 200\n"),
            Some(Rect::new(10.0, 20.5, 300.0, 200.0))
        );
    }

    #[test]
    fn rejects_broken_files() {
        assert_eq!(parse_region(""), None);
        assert_eq!(parse_region("1 2 3"), None);
        assert_eq!(parse_region("1 2 3 4 5"), None);
        assert_eq!(parse_region("1 2 0 4"), None);
        assert_eq!(parse_region("1 2 NaN 4"), None);
        assert_eq!(parse_region("a b c d"), None);
    }
}
