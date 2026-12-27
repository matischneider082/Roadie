//! Taking single files out of a ZIP archive, for collections that are only offered as one.

use crate::Result;

/// The end of an archive, the entries of its table of contents, and what comes before each file.
const END: &[u8] = b"PK\x05\x06";
const ENTRY: &[u8] = b"PK\x01\x02";
const FILE: &[u8] = b"PK\x03\x04";

/// The contents of the file called `name`, in whatever folder of the archive it is, up to `limit` bytes.
pub fn extract(archive: &[u8], name: &str, limit: usize) -> Result<Vec<u8>> {
    match find(archive, name, limit) {
        Some(Some(contents)) => Ok(contents),
        Some(None) => Err(format!("{name} is not in the archive")),
        None => Err("the archive is damaged".into()),
    }
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    let it = bytes.get(at..at + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(it) as usize)
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let it = bytes.get(at..at + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(it) as usize)
}

/// `None` when the archive makes no sense, `Some(None)` when it does not have the file.
fn find(archive: &[u8], name: &str, limit: usize) -> Option<Option<Vec<u8>>> {
    // The end may be followed by a comment of up to 64 KB.
    let tail = archive.len().saturating_sub(65_557);
    let end = tail + archive[tail..].windows(4).rposition(|w| w == END)?;
    let mut at = long(archive, end + 16)?;
    for _ in 0..short(archive, end + 10)? {
        let entry = archive.get(at..)?;
        if entry.get(..4)? != ENTRY {
            return None;
        }
        let [names, extra, comment] = [28, 30, 32].map(|at| short(entry, at));
        let path = String::from_utf8_lossy(entry.get(46..46 + names?)?);
        if path == name || path.ends_with(&format!("/{name}")) {
            return unpack(archive, entry, limit).map(Some);
        }
        at += 46 + names? + extra? + comment?;
    }
    Some(None)
}

fn unpack(archive: &[u8], entry: &[u8], limit: usize) -> Option<Vec<u8>> {
    let file = archive.get(long(entry, 42)?..)?;
    if file.get(..4)? != FILE {
        return None;
    }
    let start = 30 + short(file, 26)? + short(file, 28)?;
    let data = file.get(start..start + long(entry, 20)?)?;
    // Cap inflation by the caller's limit so a lying archive header cannot allocate unbounded memory.
    match short(entry, 10)? {
        0 if data.len() <= limit => Some(data.to_vec()),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, long(entry, 24)?.min(limit))
            .ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small archive with one file as it is and one compressed.
    fn archive(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let (mut out, mut table) = (vec![], vec![]);
        let long = |x: usize| (x as u32).to_le_bytes();
        let short = |x: usize| (x as u16).to_le_bytes();
        for (name, data, pack) in files {
            let packed = if *pack {
                miniz_oxide::deflate::compress_to_vec(data, 6)
            } else {
                data.to_vec()
            };
            let place = out.len();
            let mut about = vec![];
            about.extend([20, 0, 0, 0]);
            about.extend(short(if *pack { 8 } else { 0 }));
            about.extend([0; 8]);
            about.extend(long(packed.len()));
            about.extend(long(data.len()));
            about.extend(short(name.len()));
            about.extend([0; 2]);
            out.extend(FILE);
            out.extend(&about);
            out.extend(name.as_bytes());
            out.extend(packed);
            table.extend(ENTRY);
            table.extend([20, 0]);
            table.extend(&about);
            table.extend([0; 10]);
            table.extend(long(place));
            table.extend(name.as_bytes());
        }
        let start = out.len();
        out.extend(&table);
        out.extend(END);
        out.extend([0; 4]);
        out.extend(short(files.len()));
        out.extend(short(files.len()));
        out.extend(long(table.len()));
        out.extend(long(start));
        out.extend([0; 2]);
        out
    }

    #[test]
    fn finds_files_whatever_their_folder() {
        let sound: Vec<u8> = (0..5_000u32).map(|i| (i / 7) as u8).collect();
        let zip = archive(&[
            ("readme.txt", b"hello", false),
            ("wav/A2.wav", &sound, true),
        ]);
        assert_eq!(extract(&zip, "A2.wav", 10_000).unwrap(), sound);
        assert_eq!(extract(&zip, "wav/A2.wav", 10_000).unwrap(), sound);
        assert_eq!(extract(&zip, "readme.txt", 10_000).unwrap(), b"hello");
        assert!(extract(&zip, "2.wav", 10_000)
            .unwrap_err()
            .contains("not in"));
        assert!(extract(&zip[..zip.len() - 30], "A2.wav", 10_000).is_err());
        assert!(extract(b"", "A2.wav", 10_000).is_err());
    }

    #[test]
    fn refuses_entries_larger_than_the_caller_limit() {
        let sound: Vec<u8> = (0..5_000u32).map(|i| (i / 7) as u8).collect();
        let zip = archive(&[
            ("readme.txt", b"hello", false),
            ("wav/A2.wav", &sound, true),
        ]);
        assert!(extract(&zip, "A2.wav", 4_999).is_err());
        assert!(extract(&zip, "readme.txt", 4).is_err());
        assert_eq!(extract(&zip, "A2.wav", 5_000).unwrap(), sound);
        assert_eq!(extract(&zip, "readme.txt", 5).unwrap(), b"hello");
    }
}
