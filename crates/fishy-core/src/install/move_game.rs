//! Moving an installed game to another folder or drive (spec §6v). On one drive the folder is
//! renamed; to another drive every file is copied (anything the user keeps there goes too), the
//! records change, then the old folder is deleted. A stopped or failed copy is deleted again.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// What a move did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// Files copied (another drive), or None when the folder was renamed (same drive).
    pub copied: Option<usize>,
    /// The old folder couldn't be fully deleted after the copy.
    pub old_left: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    Stopped,
    /// A copy or rename failed; the game stays where it was.
    Io(String),
}

fn norm(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Where the game goes: `<picked>\<its folder name>`, or why it can't go there.
pub fn move_target(current: &Path, picked: &Path) -> Result<PathBuf, String> {
    if !picked.is_dir() {
        return Err("Couldn't find that folder.".into());
    }
    let (here, to) = (norm(current), norm(picked));
    let parent = current.parent().map(norm).unwrap_or_default();
    if to == parent || to == here || to.starts_with(&format!("{here}\\")) {
        return Err("Pick a folder outside the game's folder.".into());
    }
    let name = current.file_name().ok_or_else(|| "Couldn't find that folder.".to_string())?;
    let target = picked.join(name);
    if target.exists() {
        return Err(format!("There's already a folder called {} there. Pick a different folder.", name.to_string_lossy()));
    }
    Ok(target)
}

/// Both paths on the same drive letter, so a rename moves the folder at once.
pub fn same_drive(a: &Path, b: &Path) -> bool {
    super::space::drive_label(a) == super::space::drive_label(b)
}

/// Every file under `dir` (links aren't followed), as (path relative to `dir`, size).
fn files_in(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(dir.join(&rel)) else { continue };
        for e in entries.flatten() {
            let Ok(meta) = e.path().symlink_metadata() else { continue };
            let child = rel.join(e.file_name());
            if meta.is_dir() {
                todo.push(child);
            } else if meta.is_file() {
                out.push((child, meta.len()));
            }
        }
    }
    out
}

/// The size of every file in the folder.
pub fn folder_size(dir: &Path) -> u64 {
    files_in(dir).iter().map(|(_, n)| n).sum()
}

fn copy_tree(from: &Path, to: &Path, stop: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> Result<usize, MoveError> {
    let files = files_in(from);
    let total: u64 = files.iter().map(|(_, n)| n).sum();
    let io = |e: std::io::Error| MoveError::Io(e.kind().to_string());
    let mut done = 0u64;
    progress(0, total);
    std::fs::create_dir_all(to).map_err(io)?;
    let mut buf = vec![0u8; 1 << 20];
    for (rel, _) in &files {
        let dest = to.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(io)?;
        }
        let mut src = std::fs::File::open(from.join(rel)).map_err(io)?;
        let mut out = std::io::BufWriter::new(std::fs::File::create(&dest).map_err(io)?);
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(MoveError::Stopped);
            }
            let n = src.read(&mut buf).map_err(io)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(io)?;
            done += n as u64;
            progress(done, total);
        }
        out.flush().map_err(io)?;
    }
    // Empty folders the game had come along too.
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(from.join(&rel)) else { continue };
        for e in entries.flatten() {
            if e.path().symlink_metadata().is_ok_and(|m| m.is_dir()) {
                let child = rel.join(e.file_name());
                std::fs::create_dir_all(to.join(&child)).map_err(io)?;
                todo.push(child);
            }
        }
    }
    Ok(files.len())
}

/// Moves `from` to `to` (which must not exist yet). `progress(done, total)` reports copied bytes.
/// `record` saves the new place; it runs once the files are there and before the old folder is
/// deleted, and if it fails the move is undone. On a stop or failure `from` is untouched and
/// nothing is left at `to`.
pub fn move_folder(
    from: &Path,
    to: &Path,
    same_drive: bool,
    stop: &AtomicBool,
    progress: impl FnMut(u64, u64),
    record: impl FnOnce() -> Result<(), String>,
) -> Result<Moved, MoveError> {
    if same_drive {
        match std::fs::rename(from, to) {
            Ok(()) => {
                if let Err(e) = record() {
                    let _ = std::fs::rename(to, from);
                    return Err(MoveError::Io(e));
                }
                tracing::info!("move: renamed");
                return Ok(Moved { copied: None, old_left: false });
            }
            // ERROR_NOT_SAME_DEVICE: a folder mounted from elsewhere; copy instead.
            Err(e) if e.raw_os_error() == Some(17) => {}
            Err(e) => return Err(MoveError::Io(e.kind().to_string())),
        }
    }
    let copied = match copy_tree(from, to, stop, progress) {
        Ok(n) => n,
        Err(e) => {
            if e == MoveError::Stopped {
                tracing::info!("move: stopped");
            }
            let _ = std::fs::remove_dir_all(to);
            return Err(e);
        }
    };
    if let Err(e) = record() {
        let _ = std::fs::remove_dir_all(to);
        return Err(MoveError::Io(e));
    }
    tracing::info!("move: copied {copied} files");
    let old_left = std::fs::remove_dir_all(from).is_err();
    Ok(Moved { copied: Some(copied), old_left })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};

    fn game_folder(root: &Path) -> PathBuf {
        let game = root.join("Games").join("Kelp Runner");
        std::fs::create_dir_all(game.join("Content").join("Paks")).unwrap();
        std::fs::write(game.join("Kelp.exe"), vec![1u8; 3000]).unwrap();
        std::fs::write(game.join("Content").join("Paks").join("a.pak"), vec![2u8; 5000]).unwrap();
        std::fs::write(game.join("settings.ini"), b"user's own").unwrap();
        game
    }

    #[test]
    fn the_target_is_the_picked_folder_plus_the_games_folder_name() {
        let dir = tempfile::tempdir().unwrap();
        let game = game_folder(dir.path());
        let dest = dir.path().join("D");
        std::fs::create_dir(&dest).unwrap();
        assert_eq!(move_target(&game, &dest), Ok(dest.join("Kelp Runner")));
    }

    #[test]
    fn the_target_refuses_same_place_inside_existing_and_missing() {
        let dir = tempfile::tempdir().unwrap();
        let game = game_folder(dir.path());
        let outside = "Pick a folder outside the game's folder.".to_string();
        assert_eq!(move_target(&game, &dir.path().join("Games")), Err(outside.clone()), "it's already there");
        let upper = PathBuf::from(dir.path().join("GAMES").to_string_lossy().to_string());
        assert_eq!(move_target(&game, &upper), Err(outside.clone()), "Windows ignores case");
        assert_eq!(move_target(&game, &game.join("Content")), Err(outside), "inside the game's folder");
        let taken = dir.path().join("Other");
        std::fs::create_dir_all(taken.join("Kelp Runner")).unwrap();
        assert_eq!(move_target(&game, &taken), Err("There's already a folder called Kelp Runner there. Pick a different folder.".into()));
        assert_eq!(move_target(&game, &dir.path().join("nope")), Err("Couldn't find that folder.".into()));
    }

    #[test]
    fn folder_size_counts_every_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(folder_size(&game_folder(dir.path())), 3000 + 5000 + 10);
    }

    #[test]
    fn on_one_drive_the_folder_is_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let game = game_folder(dir.path());
        let target = dir.path().join("New").join("Kelp Runner");
        std::fs::create_dir(dir.path().join("New")).unwrap();
        let done = move_folder(&game, &target, true, &AtomicBool::new(false), |_, _| {}, || Ok(())).unwrap();
        assert_eq!(done, Moved { copied: None, old_left: false });
        assert!(!game.exists());
        assert_eq!(std::fs::read(target.join("settings.ini")).unwrap(), b"user's own");
    }

    #[test]
    fn to_another_drive_everything_is_copied_then_the_old_folder_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let game = game_folder(dir.path());
        let target = dir.path().join("D").join("Kelp Runner");
        std::fs::create_dir(dir.path().join("D")).unwrap();
        let mut seen = Vec::new();
        let done = move_folder(&game, &target, false, &AtomicBool::new(false), |d, t| seen.push((d, t)), || Ok(())).unwrap();
        assert_eq!(done, Moved { copied: Some(3), old_left: false });
        assert!(!game.exists());
        assert_eq!(std::fs::read(target.join("Content").join("Paks").join("a.pak")).unwrap(), vec![2u8; 5000]);
        assert_eq!(std::fs::read(target.join("settings.ini")).unwrap(), b"user's own", "the user's own files go too");
        assert_eq!(seen.last(), Some(&(8010, 8010)), "progress ends at the whole size");
    }

    #[test]
    fn stopping_a_copy_deletes_the_half_copy_and_keeps_the_game() {
        let dir = tempfile::tempdir().unwrap();
        let game = game_folder(dir.path());
        let target = dir.path().join("D").join("Kelp Runner");
        std::fs::create_dir(dir.path().join("D")).unwrap();
        let stop = AtomicBool::new(false);
        let r = move_folder(
            &game,
            &target,
            false,
            &stop,
            |d, _| {
                if d > 0 {
                    stop.store(true, Ordering::Relaxed);
                }
            },
            || panic!("nothing is recorded for a stopped move"),
        );
        assert_eq!(r, Err(MoveError::Stopped));
        assert!(!target.exists(), "the half copy is gone");
        assert!(dir.path().join("D").exists(), "the picked folder stays");
        assert_eq!(folder_size(&game), 8010, "the game is untouched");
    }

    #[test]
    fn if_the_new_place_cant_be_recorded_the_move_is_undone() {
        for same in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let game = game_folder(dir.path());
            let target = dir.path().join("D").join("Kelp Runner");
            std::fs::create_dir(dir.path().join("D")).unwrap();
            let r = move_folder(&game, &target, same, &AtomicBool::new(false), |_, _| {}, || Err("disk full".into()));
            assert!(matches!(r, Err(MoveError::Io(_))), "same drive: {same}");
            assert_eq!(folder_size(&game), 8010, "the game stays where it was (same drive: {same})");
            assert!(!target.exists(), "nothing left at the new place (same drive: {same})");
        }
    }

    #[test]
    fn same_drive_compares_drive_letters() {
        assert!(same_drive(Path::new(r"C:\Games\A"), Path::new(r"c:\Other")));
        assert!(!same_drive(Path::new(r"C:\Games\A"), Path::new(r"D:\Games")));
    }
}
