//! Move (spec §6v): the Manage box moves an installed game to another folder or drive.
use crate::AppInstall;
use fishy_core::install::move_game::{folder_size, move_folder, move_target, same_drive, MoveError};
use fishy_core::install::space::{can_create_in, check_space, free_space};
use fishy_core::install::store::InstalledGame;
use fishy_core::install::InstallError;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::Emitter;

/// Progress events at most this often.
const EMIT_EVERY: Duration = Duration::from_millis(250);

/// The game being moved (at most one) and its Stop.
#[derive(Default)]
pub struct AppMove(Mutex<Option<(String, Arc<AtomicBool>)>>);

impl AppMove {
    fn lock(&self) -> MutexGuard<'_, Option<(String, Arc<AtomicBool>)>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Starts a move of `app`: its Stop flag, or None while another move runs.
    pub fn begin(&self, app: &str) -> Option<Arc<AtomicBool>> {
        let mut current = self.lock();
        if current.is_some() {
            return None;
        }
        let stop = Arc::new(AtomicBool::new(false));
        *current = Some((app.to_string(), stop.clone()));
        Some(stop)
    }

    pub fn end(&self) {
        *self.lock() = None;
    }

    pub fn stop(&self, app: &str) {
        if let Some((a, stop)) = self.lock().as_ref()
            && a == app
        {
            stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn is_moving(&self, app: &str) -> bool {
        self.lock().as_ref().is_some_and(|(a, _)| a == app)
    }
}

/// Why the game can't be moved now, if it can't.
pub fn move_refusal(running: bool, has_download: bool, checking: bool) -> Option<&'static str> {
    if running {
        Some("Close the game first.")
    } else if has_download {
        Some(crate::downloads::GAME_BUSY)
    } else if checking {
        Some("Wait for the file check to finish.")
    } else {
        None
    }
}

/// What the confirmation shows: where the game goes and how much is moved.
#[derive(Debug, Clone, Serialize)]
pub struct MoveAsk {
    pub target: String,
    pub same_drive: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum MoveOutcome {
    Moved { old_left: bool },
    Stopped,
    Error { message: String },
}

#[derive(Clone, Serialize)]
struct MoveProgress {
    app_name: String,
    done: u64,
    total: u64,
}

fn game_record(install: &AppInstall, app_name: &str) -> Result<InstalledGame, String> {
    install.downloads.store.installed().into_iter().find(|g| g.app_name == app_name && g.parent.is_none()).ok_or_else(|| InstallError::NotInstalled.user_message())
}

/// The game, where it goes and whether that's on the same drive; refused like the Install box
/// refuses a folder (needs administrator rights, not enough space on another drive).
async fn plan(install: &AppInstall, app_name: &str, picked: &str) -> Result<(InstalledGame, PathBuf, bool, u64), String> {
    let rec = game_record(install, app_name)?;
    let target = move_target(&rec.install_path, Path::new(picked))?;
    can_create_in(&target).map_err(|folder| InstallError::NoWriteAccess { folder: folder.display().to_string() }.user_message())?;
    let same = same_drive(&rec.install_path, &target);
    let from = rec.install_path.clone();
    let size = tokio::task::spawn_blocking(move || folder_size(&from)).await.unwrap_or(0);
    if !same {
        check_space(&target, size, free_space(&target).unwrap_or(u64::MAX)).map_err(|e| e.user_message())?;
    }
    Ok((rec, target, same, size))
}

/// Checks a picked folder for the confirmation: where the game would go, or why it can't.
#[tauri::command]
pub async fn game_move_check(app_name: String, picked: String, install: tauri::State<'_, AppInstall>) -> Result<MoveAsk, String> {
    let (_, target, same_drive, size) = plan(&install, &app_name, &picked).await?;
    Ok(MoveAsk { target: target.display().to_string(), same_drive, size })
}

/// Moves the game (and its pieces, same folder); progress comes as `move-progress` events.
#[tauri::command]
pub async fn game_move(
    app: tauri::AppHandle,
    app_name: String,
    picked: String,
    install: tauri::State<'_, AppInstall>,
    running: tauri::State<'_, crate::running::AppRunning>,
    verify: tauri::State<'_, Arc<crate::verify::AppVerify>>,
    moving: tauri::State<'_, AppMove>,
) -> Result<MoveOutcome, String> {
    let installed = install.downloads.store.installed();
    let family: Vec<String> =
        installed.iter().filter(|g| g.app_name == app_name || g.parent.as_deref() == Some(app_name.as_str())).map(|g| g.app_name.clone()).collect();
    let checked = verify.is_checking(&app_name) || install.checking.is_busy(&app_name);
    if let Some(r) = move_refusal(running.contains(&app_name), family.iter().any(|a| install.downloads.has_job(a)), checked) {
        return Err(r.into());
    }
    let (rec, target, same, _) = plan(&install, &app_name, &picked).await?;
    let Some(_reserved) = install.checking.take(&app_name) else { return Err("Wait for the file check to finish.".into()) };
    let Some(stop) = moving.begin(&app_name) else { return Err("Another game is being moved. Try again when it's done.".into()) };
    let store = install.downloads.store.clone();
    let (from, to, name, events) = (rec.install_path.clone(), target.clone(), app_name.clone(), app.clone());
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut last = Instant::now() - EMIT_EVERY;
        let progress = |done: u64, total: u64| {
            if done == total || last.elapsed() >= EMIT_EVERY {
                last = Instant::now();
                let _ = events.emit("move-progress", MoveProgress { app_name: name.clone(), done, total });
            }
        };
        let record = || store.set_install_path(&name, &to).map_err(|e| e.kind().to_string());
        move_folder(&from, &target, same, &stop, progress, record)
    })
    .await;
    moving.end();
    let outcome = match result {
        Ok(Ok(m)) => {
            crate::shortcuts::refresh(&install, &app_name);
            if m.old_left {
                tracing::warn!("move: the old folder couldn't be fully deleted");
            }
            MoveOutcome::Moved { old_left: m.old_left }
        }
        Ok(Err(MoveError::Stopped)) => MoveOutcome::Stopped,
        Ok(Err(MoveError::Io(_))) | Err(_) => {
            tracing::warn!("move: failed, the game stays where it was");
            MoveOutcome::Error { message: format!("Couldn't move {}. It stays where it was.", rec.title) }
        }
    };
    let _ = app.emit("installed-changed", ());
    Ok(outcome)
}

/// Stop in the Manage box while a game is being moved.
#[tauri::command]
pub fn game_move_stop(app_name: String, moving: tauri::State<'_, AppMove>) {
    moving.stop(&app_name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_refused_while_the_game_runs_downloads_or_is_checked() {
        assert_eq!(move_refusal(true, true, true), Some("Close the game first."));
        assert_eq!(move_refusal(false, true, true), Some(crate::downloads::GAME_BUSY));
        assert_eq!(move_refusal(false, false, true), Some("Wait for the file check to finish."));
        assert_eq!(move_refusal(false, false, false), None);
    }

    #[test]
    fn only_one_move_at_a_time_and_stop_reaches_it() {
        let m = AppMove::default();
        let stop = m.begin("Kelp").unwrap();
        assert!(m.begin("Tide").is_none(), "one at a time");
        assert!(m.is_moving("Kelp") && !m.is_moving("Tide"));
        m.stop("Tide");
        assert!(!stop.load(std::sync::atomic::Ordering::Relaxed), "another game's Stop does nothing");
        m.stop("Kelp");
        assert!(stop.load(std::sync::atomic::Ordering::Relaxed));
        m.end();
        assert!(!m.is_moving("Kelp"));
        assert!(m.begin("Tide").is_some());
    }
}
