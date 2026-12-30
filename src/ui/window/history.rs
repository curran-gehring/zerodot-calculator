//! Keep the rendered lines, including reuse values, so reopening doesn't
//! re-evaluate dates or change the angle mode of old calculations.
use super::{TAPE_MAX, TapeItem};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn path() -> io::Result<PathBuf> {
    let base =
        std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("Missing LocalAppData"))?;
    let file = if cfg!(debug_assertions) {
        "tape-dev.json"
    } else {
        "tape.json"
    };
    Ok(PathBuf::from(base).join("ZeroDot Calculator").join(file))
}

pub(super) fn load() -> Vec<TapeItem> {
    path().and_then(|p| read(&p)).unwrap_or_default()
}

fn read(path: &Path) -> io::Result<Vec<TapeItem>> {
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > MAX_BYTES {
        return Err(io::Error::other("Tape too large"));
    }
    let lines: Vec<TapeItem> = serde_json::from_reader(io::BufReader::new(file))?;
    if lines.len() > TAPE_MAX
        || lines.iter().any(|item| {
            let TapeItem::Line(l) = item else {
                return false;
            };
            let m = &l.text;
            m.len() != m.levels().len()
                || m.roots().iter().any(|r| r.sign >= r.end || r.end > m.len())
                || l.reuse
                    .as_ref()
                    .is_some_and(|v| !v.chars().all(|c| c.is_ascii_digit() || ".+-eE".contains(c)))
        })
    {
        return Err(io::Error::other("Invalid tape"));
    }
    Ok(lines)
}

const MAX_BYTES: u64 = 32 * 1024 * 1024;

pub(super) fn save(lines: &[TapeItem]) -> io::Result<()> {
    store(&path()?, lines)
}

fn store(path: &Path, lines: &[TapeItem]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    if lines.is_empty() {
        for file in [tmp.as_path(), path] {
            if let Err(e) = fs::remove_file(file)
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(e);
            }
        }
        return Ok(());
    }
    fs::create_dir_all(path.parent().unwrap())?;
    let data = serde_json::to_vec(lines)?;
    if data.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("Tape too large"));
    }
    fs::write(&tmp, data)?;
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zerodot::{Angle, Calc, Editor};

    #[test]
    fn round_trip_replace_clear_and_reject_invalid_geometry() {
        let path = std::env::temp_dir().join(format!("zerodot-test-{}.json", std::process::id()));
        let mut e = Editor::new();
        for c in "sqrt(9)+2^3".chars() {
            e.insert_char(c);
        }
        let mut tape: Vec<_> = e
            .commit(&mut Calc::new(), Angle::Deg)
            .unwrap()
            .into_iter()
            .map(TapeItem::Line)
            .collect();
        store(&path, &tape).unwrap();
        tape.push(TapeItem::Gap);
        store(&path, &tape).unwrap();
        let loaded = read(&path).unwrap();
        assert_eq!(loaded, tape);
        assert_eq!(super::super::last_total(&loaded), Some("11"));
        let mut invalid = serde_json::to_value(&tape).unwrap();
        invalid[0]["Line"]["text"]["levels"] = serde_json::json!([]);
        fs::write(&path, invalid.to_string()).unwrap();
        assert!(read(&path).is_err());
        store(&path, &[]).unwrap();
        assert!(!path.exists());
    }
}
