//! The small files an app keeps between two starts, for one person, who alone can read them. A
//! new one is written beside the old one and renamed into place, so a crash or a full disk never
//! leaves half a file.

use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Where the app's window keeps `name`: `$XDG_STATE_HOME` (when that is an absolute path) or
/// `~/.local/state`, then `pikko/apps`.
pub fn state_file(xdg_state_home: Option<&str>, home: &Path, name: &str) -> PathBuf {
    let state = match xdg_state_home.map(Path::new) {
        Some(dir) if dir.is_absolute() => dir.to_owned(),
        _ => home.join(".local/state"),
    };
    state.join("pikko/apps").join(name)
}

/// What `file` holds, or `None` when there is none. A link, a folder or anything else that isn't
/// a plain file, and one of more than `max` bytes, isn't ours and is an error.
pub fn read(file: &Path, max: u64) -> io::Result<Option<Vec<u8>>> {
    let not_ours = |why: &str| Err(io::Error::new(io::ErrorKind::InvalidData, why));
    match fs::symlink_metadata(file) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return not_ours("it isn't a plain file"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    }
    let mut bytes = Vec::new();
    File::open(file)?
        .take(max.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return not_ours("it is far too big");
    }
    Ok(Some(bytes))
}

/// Writes `file` in one step: what was there stays until the new one is safely on the disk. Its
/// folder is made, or closed to everyone else.
pub fn write(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    fs::set_permissions(dir, Permissions::from_mode(0o700))?;
    let mut beside = name.to_owned();
    beside.push(".new");
    let new = dir.join(beside);
    // Left by a computer that lost power while writing. (A link is removed, not followed.)
    let _ = fs::remove_file(&new);
    let written = (|| {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&new)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&new, file)?;
        File::open(dir)?.sync_all()
    })();
    if written.is_err() {
        // On a full disk this gives back what little it took.
        let _ = fs::remove_file(&new);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = fs::read_dir(dir)
            .expect("a folder")
            .map(|e| e.expect("there").file_name().into_string().expect("text"))
            .collect();
        all.sort();
        all
    }

    #[test]
    fn what_was_written_reads_back() {
        let tmp = tempfile::tempdir().expect("a folder");
        let file = tmp.path().join("pikko/apps/clock.json");
        assert_eq!(read(&file, 100).expect("no error"), None, "nothing yet");
        for text in ["one", "", "three"] {
            write(&file, text.as_bytes()).expect("written");
            assert_eq!(
                read(&file, 100).expect("read").as_deref(),
                Some(text.as_bytes())
            );
        }
        assert_eq!(names(file.parent().expect("a folder")), ["clock.json"]);
    }

    #[test]
    fn only_the_person_can_read_it() {
        let tmp = tempfile::tempdir().expect("a folder");
        let dir = tmp.path().join("pikko/apps");
        fs::create_dir_all(&dir).expect("made");
        fs::set_permissions(&dir, Permissions::from_mode(0o755)).expect("set");
        let file = dir.join("clock.json");
        fs::write(&file, b"old").expect("written");
        fs::set_permissions(&file, Permissions::from_mode(0o644)).expect("set");
        write(&file, b"new").expect("written");
        let mode = |p: &Path| fs::metadata(p).expect("there").permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&file)), (0o700, 0o600));
    }

    #[test]
    fn what_stands_in_the_way_of_a_new_one_goes() {
        let tmp = tempfile::tempdir().expect("a folder");
        let file = tmp.path().join("clock.json");
        let new = tmp.path().join("clock.json.new");
        // Half a file, and a link to something that isn't ours.
        fs::write(&new, b"{\"versi").expect("written");
        write(&file, b"one").expect("written over it");
        let other = tmp.path().join("other");
        fs::write(&other, b"theirs").expect("written");
        symlink(&other, &new).expect("a link");
        write(&file, b"two").expect("written over it");
        assert_eq!(fs::read(&other).expect("there"), b"theirs");
        assert_eq!(fs::read(&file).expect("there"), b"two");
        assert_eq!(names(tmp.path()), ["clock.json", "other"]);
    }

    #[test]
    fn what_isnt_ours_isnt_read() {
        let tmp = tempfile::tempdir().expect("a folder");
        let file = tmp.path().join("clock.json");
        fs::write(&file, b"12345").expect("written");
        assert_eq!(
            read(&file, 5).expect("as big as it may be").as_deref(),
            Some(&b"12345"[..])
        );
        assert!(read(&file, 4).is_err(), "a byte too many");
        let link = tmp.path().join("link.json");
        symlink(&file, &link).expect("a link");
        assert!(read(&link, 100).is_err(), "a link");
        assert!(read(tmp.path(), 100).is_err(), "a folder");
    }

    #[test]
    fn a_folder_that_cant_be_made_is_an_error() {
        let tmp = tempfile::tempdir().expect("a folder");
        // A file stands where the folder would be. (Tests run as root in places, so taking away
        // the right to write would not do.)
        fs::write(tmp.path().join("pikko"), b"").expect("written");
        assert!(write(&tmp.path().join("pikko/apps/clock.json"), b"x").is_err());
        assert_eq!(names(tmp.path()), ["pikko"]);
    }

    #[test]
    fn it_is_where_the_state_of_apps_belongs() {
        let home = Path::new("/home/ann");
        for (xdg, wanted) in [
            (None, "/home/ann/.local/state/pikko/apps/clock.json"),
            (Some("/data/state"), "/data/state/pikko/apps/clock.json"),
            // One that isn't absolute doesn't count (the XDG base directory rules).
            (
                Some("state"),
                "/home/ann/.local/state/pikko/apps/clock.json",
            ),
            (Some(""), "/home/ann/.local/state/pikko/apps/clock.json"),
        ] {
            assert_eq!(state_file(xdg, home, "clock.json"), Path::new(wanted));
        }
    }
}
