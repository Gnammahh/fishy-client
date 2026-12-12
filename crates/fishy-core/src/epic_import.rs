//! Games already installed by Epic's own launcher (spec §6g). Read-only: nothing here ever
//! writes to Epic's folders.
use crate::install::manifest::{parse_manifest, Manifest};
use crate::install::store::{file_path, InstallStore, InstalledGame, JobInfo};
use serde::Deserialize;
use std::io;
use std::path::{Path, PathBuf};

/// One game from Epic's list, with only the fields Fishy Client uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpicItem {
    pub app_name: String,
    /// Epic's `DisplayName`; the Library's title is shown instead when there is one.
    pub title: String,
    pub install_path: PathBuf,
    pub installation_guid: String,
    pub version: String,
    pub namespace: String,
    pub catalog_item_id: String,
    /// For an add-on piece in its game's folder (Fortnite's Save the World Content), the game's
    /// app name (spec §6n). Such pieces are imported with their game, never on their own.
    pub parent: Option<String>,
}

/// The `.item` file as Epic writes it. Everything else in it is ignored.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawItem {
    #[serde(default)]
    app_name: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    install_location: String,
    #[serde(default)]
    installation_guid: String,
    #[serde(default)]
    app_version_string: String,
    #[serde(default)]
    catalog_namespace: String,
    #[serde(default)]
    catalog_item_id: String,
    #[serde(default)]
    main_game_app_name: String,
    #[serde(default, rename = "bIsIncompleteInstall")]
    incomplete: bool,
}

/// `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests`, where Epic keeps one `.item` per install.
pub fn epic_manifests_dir() -> Option<PathBuf> {
    let base = std::env::var_os("PROGRAMDATA")?;
    Some(crate::epic::LAUNCHER_MANIFESTS_DIR.iter().fold(PathBuf::from(base), |p, part| p.join(part)))
}

/// Where Epic's launcher keeps its list of installs. The old launcher wrote one `.item` per
/// install under `%PROGRAMDATA%`; the new one (eglv2, December 2026) keeps
/// `%LOCALAPPDATA%\com.epicgames.eglv2\installations.jsonl`, with titles in its catalog cache.
/// Both are read, so it works before and after Epic moves a PC to the new launcher.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EpicSource {
    pub items_dir: Option<PathBuf>,
    pub v2_list: Option<PathBuf>,
    pub v2_catalog: Option<PathBuf>,
}

impl EpicSource {
    /// Both launchers' places on this PC (they need not exist).
    pub fn find() -> Self {
        let v2 = std::env::var_os("LOCALAPPDATA").map(|b| PathBuf::from(b).join(crate::epic::LAUNCHER_V2_DIR));
        EpicSource {
            items_dir: epic_manifests_dir(),
            v2_list: v2.as_ref().map(|d| d.join(crate::epic::LAUNCHER_V2_LIST)),
            v2_catalog: v2.map(|d| crate::epic::LAUNCHER_V2_CATALOG.iter().fold(d, |p, part| p.join(part))),
        }
    }

    /// Every fully installed game either launcher lists (see [`scan`]).
    pub fn scan(&self) -> Vec<EpicItem> {
        let mut items = self.items_dir.as_deref().map(read_items_dir).unwrap_or_default();
        items.extend(self.v2_entries().into_iter().filter_map(|(e, parent)| e.to_item(parent, &self.v2_titles())));
        finish(items)
    }

    /// Whether either launcher lists `app` at all, finished or not (spec §6u).
    pub fn has(&self, app: &str) -> bool {
        self.items_dir.as_deref().is_some_and(|d| epic_has(d, app)) || self.v2_entries().iter().any(|(e, _)| e.artifact_id == app)
    }

    /// The new launcher's installs still listed: each line replaces the one before it for the
    /// same installation, and a `deleted` line removes it. With the parent's app name.
    fn v2_entries(&self) -> Vec<(V2Entry, Option<String>)> {
        let Some(text) = self.v2_list.as_deref().and_then(|p| std::fs::read_to_string(p).ok()) else { return Vec::new() };
        let mut by_id: Vec<V2Entry> = Vec::new();
        for line in text.trim_start_matches('\u{FEFF}').lines() {
            let Ok(e) = serde_json::from_str::<V2Entry>(line) else { continue };
            if e.installation_id.is_empty() {
                continue; // the header line
            }
            by_id.retain(|x| x.installation_id != e.installation_id);
            if !e.deleted {
                by_id.push(e);
            }
        }
        let parent_of = |e: &V2Entry| e.parent_installation_id.as_ref().and_then(|id| by_id.iter().find(|x| &x.installation_id == id)).map(|x| x.artifact_id.clone());
        by_id.iter().map(|e| (e.clone(), parent_of(e))).collect()
    }

    /// Titles by catalog item id, from the new launcher's catalog cache (none if it's missing).
    fn v2_titles(&self) -> std::collections::HashMap<String, String> {
        let Some(bytes) = self.v2_catalog.as_deref().and_then(|p| std::fs::read(p).ok()) else { return Default::default() };
        let bytes = bytes.strip_prefix("\u{FEFF}".as_bytes()).unwrap_or(&bytes);
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) else { return Default::default() };
        v["items"]
            .as_object()
            .map(|m| m.iter().filter_map(|(id, it)| it["item"]["title"].as_str().map(|t| (id.clone(), t.to_string()))).collect())
            .unwrap_or_default()
    }
}

/// One line of the new launcher's `installations.jsonl`. Everything else in it is ignored.
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct V2Entry {
    #[serde(default)]
    installation_id: String,
    #[serde(default)]
    deleted: bool,
    #[serde(default)]
    complete: bool,
    #[serde(default)]
    dir: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    namespace: String,
    #[serde(default)]
    item_id: String,
    #[serde(default)]
    artifact_id: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    parent_installation_id: Option<String>,
}

impl V2Entry {
    /// A finished Windows install whose folder is there, as an item.
    fn to_item(&self, parent: Option<String>, titles: &std::collections::HashMap<String, String>) -> Option<EpicItem> {
        let install_path = PathBuf::from(&self.dir);
        let windows = self.platform.is_empty() || self.platform.eq_ignore_ascii_case("windows");
        if !self.complete || !windows || self.artifact_id.is_empty() || self.dir.is_empty() || !install_path.is_dir() {
            return None;
        }
        Some(EpicItem {
            app_name: self.artifact_id.clone(),
            title: titles.get(&self.item_id).cloned().unwrap_or_else(|| self.artifact_id.clone()),
            install_path,
            installation_guid: self.installation_id.clone(),
            version: self.version.clone(),
            namespace: self.namespace.clone(),
            catalog_item_id: self.item_id.clone(),
            parent,
        })
    }
}

/// True when Epic's launcher lists `app` at all, finished or not (spec §6u). A piece it lists
/// must not be removed by Fishy Client: the game reads Epic's list and looks for the piece's
/// files ("Pak not found" in Fortnite).
pub fn epic_has(dir: &Path, app: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("item"))).any(|p| {
        let Ok(bytes) = std::fs::read(&p) else { return false };
        let bytes = bytes.strip_prefix("\u{FEFF}".as_bytes()).unwrap_or(&bytes);
        serde_json::from_slice::<RawItem>(bytes).is_ok_and(|raw| raw.app_name == app)
    })
}

/// Of `(piece, game)` pairs Fishy Client has recorded, the pieces Epic's launcher removed: it
/// still lists the game but not the piece. Without Epic's launcher (no game listed), none.
pub fn pieces_gone_from_epic<'a>(src: &EpicSource, pieces: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<String> {
    pieces.into_iter().filter(|(piece, game)| src.has(game) && !src.has(piece)).map(|(piece, _)| piece.to_string()).collect()
}

fn read_item(path: &Path) -> Option<EpicItem> {
    let bytes = std::fs::read(path).ok()?;
    let bytes = bytes.strip_prefix("\u{FEFF}".as_bytes()).unwrap_or(&bytes);
    let raw: RawItem = serde_json::from_slice(bytes).ok()?;
    let addon = !raw.main_game_app_name.is_empty() && raw.main_game_app_name != raw.app_name;
    let install_path = PathBuf::from(&raw.install_location);
    if raw.incomplete || raw.app_name.is_empty() || raw.install_location.is_empty() || !install_path.is_dir() {
        return None;
    }
    Some(EpicItem {
        parent: addon.then(|| raw.main_game_app_name.clone()),
        app_name: raw.app_name,
        title: raw.display_name,
        install_path,
        installation_guid: raw.installation_guid,
        version: raw.app_version_string,
        namespace: raw.catalog_namespace,
        catalog_item_id: raw.catalog_item_id,
    })
}

/// Every fully installed game in Epic's list (add-ons, unfinished installs and missing
/// folders left out), sorted by title, one per app.
pub fn scan(dir: &Path) -> Vec<EpicItem> {
    finish(read_items_dir(dir))
}

/// The old launcher's `.item` files, as items (finished installs with a folder).
fn read_items_dir(dir: &Path) -> Vec<EpicItem> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("item")) && p.is_file())
        .filter_map(|p| read_item(&p))
        .collect()
}

/// Sorted by title, one per app, and add-ons only in their game's folder.
fn finish(mut items: Vec<EpicItem>) -> Vec<EpicItem> {
    items.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then_with(|| a.app_name.cmp(&b.app_name)));
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert(i.app_name.clone()));
    // An add-on only counts in its game's folder; elsewhere it isn't a piece Fishy can handle.
    let homes: Vec<(String, PathBuf)> = items.iter().filter(|i| i.parent.is_none()).map(|i| (i.app_name.clone(), i.install_path.clone())).collect();
    items.retain(|i| i.parent.as_ref().is_none_or(|p| homes.iter().any(|(app, path)| app == p && *path == i.install_path)));
    items
}

/// A game's add-on pieces from Epic's list (same folder), by app name (spec §6n).
pub fn pieces_of<'a>(items: &'a [EpicItem], game: &EpicItem) -> Vec<&'a EpicItem> {
    let mut pieces: Vec<&EpicItem> = items.iter().filter(|i| i.parent.as_deref() == Some(game.app_name.as_str()) && i.install_path == game.install_path).collect();
    pieces.sort_by(|a, b| a.app_name.cmp(&b.app_name));
    pieces
}

/// The game's own copy of its manifest, `<folder>\.egstore\<InstallationGuid>.manifest`.
pub fn local_manifest(item: &EpicItem) -> Option<Vec<u8>> {
    let guid = &item.installation_guid;
    if guid.is_empty() || guid.contains(['/', '\\', ':', '.']) {
        return None;
    }
    std::fs::read(item.install_path.join(crate::epic::EGSTORE_DIR).join(format!("{guid}.manifest"))).ok()
}

/// The manifest, if it parses. Its own app name isn't compared: Epic often puts the build's name
/// there ("SugarStaging" for "Sugar"). The file is tied to this install by its InstallationGuid.
pub fn usable_manifest(_item: &EpicItem, bytes: &[u8]) -> Option<Manifest> {
    parse_manifest(bytes).ok()
}

/// What the size check found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileCheck {
    /// `(sha1 hex, name)` of every file that's there with the right size.
    pub good: Vec<(String, String)>,
    pub bad_files: usize,
    /// The manifest sizes of the missing or damaged files.
    pub bad_bytes: u64,
}

impl FileCheck {
    pub fn all_good(&self) -> bool {
        self.bad_files == 0
    }
}

/// Every manifest file must exist with the manifest's size (no SHA-1: too slow for big games).
pub fn check_files(root: &Path, m: &Manifest) -> FileCheck {
    let mut check = FileCheck::default();
    for f in &m.files {
        let ok = file_path(root, &f.filename).ok().and_then(|p| std::fs::metadata(p).ok()).is_some_and(|md| md.is_file() && md.len() == f.size());
        if ok {
            check.good.push((hex::encode(f.sha1), f.filename.clone()));
        } else {
            check.bad_files += 1;
            check.bad_bytes += f.size();
        }
    }
    check
}

/// The download record for an imported game; `imported` keeps Cancel off its files.
pub fn import_job(item: &EpicItem, title: &str, m: &Manifest, base_urls: Vec<String>, parts: Option<Vec<String>>) -> JobInfo {
    JobInfo {
        app_name: item.app_name.clone(),
        title: title.to_string(),
        namespace: item.namespace.clone(),
        catalog_item_id: item.catalog_item_id.clone(),
        install_path: item.install_path.clone(),
        download_size: m.chunks.iter().map(|c| c.file_size).sum(),
        install_size: m.install_size(),
        base_urls,
        update_from: None,
        imported: true,
        parts,
        parent: item.parent.clone(),
    }
}

/// Every file is there: record the game as installed, like a finished install.
pub fn add_installed(store: &InstallStore, job: &JobInfo, bytes: &[u8], m: &Manifest) -> io::Result<InstalledGame> {
    store.save_job(job, bytes)?;
    store.finish_install(job, m)
}

/// Some files are missing: save a download whose resume list already holds the good ones,
/// so only the rest are downloaded.
pub fn save_repair(store: &InstallStore, job: &JobInfo, bytes: &[u8], check: &FileCheck) -> io::Result<()> {
    store.save_job(job, bytes)?;
    for (sha1, name) in &check.good {
        store.mark_finished(&job.app_name, sha1, name)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- The new Epic launcher (eglv2, December 2026): installations.jsonl ----

    /// A folder for one game, so its install counts (missing folders are skipped).
    fn folder(root: &Path, name: &str) -> String {
        let p = root.join(name);
        std::fs::create_dir_all(&p).unwrap();
        p.display().to_string()
    }

    /// The new launcher's files as found on the user's PC on 2026-12-12: a header line, one line
    /// per install, later lines that mark installs deleted; titles from its catalog cache.
    fn v2(root: &Path, extra: &[serde_json::Value]) -> EpicSource {
        let fortnite = folder(root, "Fortnite");
        let rl = folder(root, "rocketleague");
        let mut lines = vec![
            serde_json::json!({"version": 1, "writtenAt": "2026-12-10T21:17:40Z", "entries": 4}),
            serde_json::json!({"installationId": "RL1", "complete": true, "dir": rl, "platform": "Windows", "namespace": "ns-rl", "itemId": "item-rl", "artifactId": "Sugar", "version": "++Prime+Update60", "launchExecutable": "Binaries/Win64/Launcher.exe"}),
            serde_json::json!({"installationId": "FN1", "complete": true, "dir": fortnite, "platform": "Windows", "namespace": "fn", "itemId": "item-fn", "artifactId": "Fortnite", "version": "44.00"}),
            serde_json::json!({"installationId": "LEGO1", "complete": true, "dir": fortnite, "platform": "Windows", "namespace": "fn", "itemId": "item-lego", "artifactId": "Lego", "version": "44.00", "parentInstallationId": "FN1"}),
            serde_json::json!({"installationId": "HALF", "complete": false, "dir": folder(root, "Half"), "platform": "Windows", "namespace": "ns", "itemId": "item-half", "artifactId": "Half", "version": "1"}),
        ];
        lines.extend(extra.iter().cloned());
        let list = root.join("installations.jsonl");
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&list, format!("\u{FEFF}{text}")).unwrap();
        let catalog = root.join("catalog-cache.json");
        let item = |title: &str| serde_json::json!({"item": {"title": title}});
        std::fs::write(&catalog, serde_json::json!({"items": {"item-rl": item("Rocket League®"), "item-lego": item("LEGO® Fortnite Content")}}).to_string()).unwrap();
        EpicSource { items_dir: None, v2_list: Some(list), v2_catalog: Some(catalog) }
    }

    #[test]
    fn the_new_launchers_list_gives_the_same_items_as_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let src = v2(dir.path(), &[]);
        let items = src.scan();
        let rl = items.iter().find(|i| i.app_name == "Sugar").expect("Rocket League");
        assert_eq!(rl.title, "Rocket League®", "title from the catalog cache");
        assert_eq!(rl.installation_guid, "RL1", "the name of its .egstore file list");
        assert_eq!((rl.namespace.as_str(), rl.catalog_item_id.as_str(), rl.version.as_str()), ("ns-rl", "item-rl", "++Prime+Update60"));
        assert_eq!(rl.install_path, dir.path().join("rocketleague"));
        assert_eq!(rl.parent, None);
        let lego = items.iter().find(|i| i.app_name == "Lego").expect("its add-on piece");
        assert_eq!(lego.parent.as_deref(), Some("Fortnite"), "the parent's installation id becomes its app name");
        let fortnite = items.iter().find(|i| i.app_name == "Fortnite").unwrap();
        assert_eq!(fortnite.title, "Fortnite", "no catalog title: the app name");
        assert!(items.iter().all(|i| i.app_name != "Half"), "unfinished installs are left out");
    }

    #[test]
    fn a_later_line_can_delete_an_install() {
        let dir = tempfile::tempdir().unwrap();
        let src = v2(dir.path(), &[serde_json::json!({"installationId": "FN1", "deleted": true}), serde_json::json!({"installationId": "LEGO1", "deleted": true})]);
        let names: Vec<String> = src.scan().into_iter().map(|i| i.app_name).collect();
        assert_eq!(names, vec!["Sugar".to_string()]);
        assert!(!src.has("Fortnite") && !src.has("Lego"));
        assert!(src.has("Sugar"));
    }

    #[test]
    fn has_counts_every_listed_install_even_an_unfinished_one() {
        let dir = tempfile::tempdir().unwrap();
        let src = v2(dir.path(), &[]);
        assert!(src.has("Lego") && src.has("Fortnite") && src.has("Half"));
        assert!(!src.has("Stw"));
    }

    #[test]
    fn pieces_the_new_launcher_removed_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let src = v2(dir.path(), &[serde_json::json!({"installationId": "LEGO1", "deleted": true})]);
        assert_eq!(pieces_gone_from_epic(&src, [("Lego", "Fortnite"), ("Stw", "Fortnite")]), vec!["Lego".to_string(), "Stw".to_string()]);
        let gone = v2(dir.path(), &[serde_json::json!({"installationId": "FN1", "deleted": true})]);
        assert!(pieces_gone_from_epic(&gone, [("Lego", "Fortnite")]).is_empty(), "the game isn't listed: nothing is decided");
    }

    #[test]
    fn a_broken_or_missing_list_counts_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path().join("installations.jsonl");
        std::fs::write(&list, "{ not json\n").unwrap();
        let src = EpicSource { items_dir: None, v2_list: Some(list), v2_catalog: None };
        assert!(src.scan().is_empty() && !src.has("Sugar"));
        let none = EpicSource { items_dir: None, v2_list: Some(dir.path().join("nope.jsonl")), v2_catalog: None };
        assert!(none.scan().is_empty());
    }

    #[test]
    fn both_launchers_lists_are_read_together() {
        let dir = tempfile::tempdir().unwrap();
        let mut src = v2(dir.path(), &[]);
        let old = dir.path().join("Manifests");
        std::fs::create_dir_all(&old).unwrap();
        write_item(&old, "OLD1", &serde_json::json!({"AppName": "Tide", "DisplayName": "Tidepool", "InstallLocation": folder(dir.path(), "Tide"), "InstallationGuid": "OLD1", "CatalogNamespace": "ns", "CatalogItemId": "c"}));
        src.items_dir = Some(old);
        let names: Vec<String> = src.scan().into_iter().map(|i| i.app_name).collect();
        assert!(names.contains(&"Tide".to_string()) && names.contains(&"Sugar".to_string()), "{names:?}");
        assert!(src.has("Tide") && src.has("Sugar"));
    }


    fn item_json(app: &str, title: &str, folder: &Path, guid: &str) -> serde_json::Value {
        serde_json::json!({
            "FormatVersion": 0,
            "bIsIncompleteInstall": false,
            "AppName": app,
            "DisplayName": title,
            "InstallLocation": folder,
            "InstallationGuid": guid,
            "AppVersionString": "1.0.3",
            "CatalogNamespace": "ns",
            "CatalogItemId": "cat",
            "MainGameAppName": "",
            "LaunchExecutable": "Game.exe",
        })
    }

    fn write_item(dir: &Path, guid: &str, json: &serde_json::Value) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(format!("{guid}.item")), serde_json::to_vec(json).unwrap()).unwrap();
    }

    #[test]
    fn says_which_pieces_epics_launcher_still_has() {
        // Removing a piece Epic still lists breaks the game: Fortnite looks for its files.
        let env = tempfile::tempdir().unwrap();
        let dir = env.path().join("Manifests");
        let folder = env.path().join("Fortnite");
        write_item(&dir, "G1", &item_json("Fortnite", "Fortnite", &folder, "G1"));
        let mut lego = item_json("Lego", "LEGO Fortnite", &folder, "G2");
        lego["MainGameAppName"] = "Fortnite".into();
        write_item(&dir, "G2", &lego);
        assert!(epic_has(&dir, "Lego"));
        assert!(epic_has(&dir, "Fortnite"));
        assert!(!epic_has(&dir, "Stw"));
        assert!(!epic_has(&env.path().join("missing"), "Lego"), "no Epic launcher: nothing listed");
    }

    #[test]
    fn finds_pieces_epics_launcher_removed_from_a_game_it_still_has() {
        let env = tempfile::tempdir().unwrap();
        let dir = env.path().join("Manifests");
        let folder = env.path().join("Fortnite");
        write_item(&dir, "G1", &item_json("Fortnite", "Fortnite", &folder, "G1"));
        let mut stw = item_json("Stw", "Save the World", &folder, "G3");
        stw["MainGameAppName"] = "Fortnite".into();
        write_item(&dir, "G3", &stw);
        // Fishy has LEGO and Save the World; Epic's launcher only still has Save the World.
        assert_eq!(pieces_gone_from_epic(&EpicSource { items_dir: Some(dir.clone()), ..Default::default() }, [("Lego", "Fortnite"), ("Stw", "Fortnite")]), vec!["Lego".to_string()]);
        // Epic doesn't have the game itself: nothing is assumed gone (no Epic launcher, say).
        assert!(pieces_gone_from_epic(&EpicSource { items_dir: Some(dir.clone()), ..Default::default() }, [("Reef", "Other")]).is_empty());
        assert!(pieces_gone_from_epic(&EpicSource { items_dir: Some(env.path().join("missing")), ..Default::default() }, [("Lego", "Fortnite")]).is_empty());
    }

    struct Env {
        dir: tempfile::TempDir,
    }
    impl Env {
        fn new() -> Self {
            Self { dir: tempfile::tempdir().unwrap() }
        }
        fn manifests(&self) -> PathBuf {
            self.dir.path().join("Manifests")
        }
        fn game_folder(&self, name: &str) -> PathBuf {
            let p = self.dir.path().join("Epic Games").join(name);
            std::fs::create_dir_all(&p).unwrap();
            p
        }
    }

    #[test]
    fn reads_a_game() {
        let e = Env::new();
        let folder = e.game_folder("Sol");
        write_item(&e.manifests(), "AAA", &item_json("Sol", "Sol Cesto", &folder, "AAA"));
        assert_eq!(
            scan(&e.manifests()),
            vec![EpicItem {
                app_name: "Sol".into(),
                title: "Sol Cesto".into(),
                install_path: folder,
                installation_guid: "AAA".into(),
                version: "1.0.3".into(),
                namespace: "ns".into(),
                catalog_item_id: "cat".into(),
                parent: None,
            }]
        );
    }

    #[test]
    fn scan_keeps_add_ons_with_their_game() {
        let e = Env::new();
        let folder = e.game_folder("Fortnite");
        write_item(&e.manifests(), "MAIN", &item_json("Fortnite", "Fortnite", &folder, "MAIN"));
        let mut addon = item_json("aa31", "Fortnite Save the World Content", &folder, "ADD");
        addon["MainGameAppName"] = "Fortnite".into();
        write_item(&e.manifests(), "ADD", &addon);
        let mut elsewhere = item_json("bb42", "Somewhere else", &e.game_folder("Other"), "OTH");
        elsewhere["MainGameAppName"] = "Fortnite".into();
        write_item(&e.manifests(), "OTH", &elsewhere);
        let got: Vec<(String, Option<String>)> = scan(&e.manifests()).into_iter().map(|i| (i.app_name, i.parent)).collect();
        assert_eq!(got, vec![("Fortnite".into(), None), ("aa31".into(), Some("Fortnite".into()))]);
    }

    #[test]
    fn pieces_of_finds_the_add_ons() {
        let e = Env::new();
        let folder = e.game_folder("Fortnite");
        write_item(&e.manifests(), "MAIN", &item_json("Fortnite", "Fortnite", &folder, "MAIN"));
        for (app, guid) in [("bb", "B"), ("aa", "A")] {
            let mut addon = item_json(app, app, &folder, guid);
            addon["MainGameAppName"] = "Fortnite".into();
            write_item(&e.manifests(), guid, &addon);
        }
        write_item(&e.manifests(), "SOL", &item_json("Sol", "Sol", &e.game_folder("Sol"), "SOL"));
        let items = scan(&e.manifests());
        let game = items.iter().find(|i| i.app_name == "Fortnite").unwrap();
        let pieces: Vec<&str> = pieces_of(&items, game).into_iter().map(|i| i.app_name.as_str()).collect();
        assert_eq!(pieces, vec!["aa", "bb"]);
    }

    #[test]
    fn import_job_carries_parts_and_parent() {
        let e = Env::new();
        let mut item = epic_game(&e);
        item.parent = Some("Fortnite".into());
        let j = import_job(&item, "Piece", &sample(), Vec::new(), Some(vec!["A".into()]));
        assert_eq!(j.parts, Some(vec!["A".to_string()]));
        assert_eq!(j.parent.as_deref(), Some("Fortnite"));
        assert_eq!((j.namespace.as_str(), j.catalog_item_id.as_str()), ("ns", "cat"));
    }

    #[test]
    fn main_game_naming_itself_is_kept() {
        let e = Env::new();
        let folder = e.game_folder("Sol");
        let mut j = item_json("Sol", "Sol Cesto", &folder, "AAA");
        j["MainGameAppName"] = "Sol".into();
        write_item(&e.manifests(), "AAA", &j);
        assert_eq!(scan(&e.manifests()).len(), 1);
    }

    #[test]
    fn incomplete_install_skipped() {
        let e = Env::new();
        let mut j = item_json("Sol", "Sol Cesto", &e.game_folder("Sol"), "AAA");
        j["bIsIncompleteInstall"] = true.into();
        write_item(&e.manifests(), "AAA", &j);
        assert!(scan(&e.manifests()).is_empty());
    }

    #[test]
    fn missing_folder_skipped() {
        let e = Env::new();
        let gone = e.dir.path().join("Epic Games").join("Gone");
        write_item(&e.manifests(), "AAA", &item_json("Gone", "Gone", &gone, "AAA"));
        assert!(scan(&e.manifests()).is_empty());
    }

    #[test]
    fn broken_json_and_other_files_skipped() {
        let e = Env::new();
        let folder = e.game_folder("Sol");
        write_item(&e.manifests(), "AAA", &item_json("Sol", "Sol Cesto", &folder, "AAA"));
        std::fs::write(e.manifests().join("BAD.item"), b"{ not json").unwrap();
        std::fs::write(e.manifests().join("notes.txt"), b"{}").unwrap();
        std::fs::create_dir_all(e.manifests().join("Pending")).unwrap();
        assert_eq!(scan(&e.manifests()).len(), 1);
    }

    #[test]
    fn reads_item_with_bom() {
        let e = Env::new();
        let folder = e.game_folder("rl");
        let mut bytes = "\u{FEFF}".as_bytes().to_vec();
        bytes.extend(serde_json::to_vec(&item_json("Sugar", "Rocket League®", &folder, "RL")).unwrap());
        std::fs::create_dir_all(e.manifests()).unwrap();
        std::fs::write(e.manifests().join("RL.item"), bytes).unwrap();
        assert_eq!(scan(&e.manifests())[0].title, "Rocket League®");
    }

    #[test]
    fn sorted_by_title_and_one_per_app() {
        let e = Env::new();
        let b = e.game_folder("b");
        let a = e.game_folder("a");
        write_item(&e.manifests(), "B", &item_json("B", "beta", &b, "B"));
        write_item(&e.manifests(), "A", &item_json("A", "Alpha", &a, "A"));
        write_item(&e.manifests(), "A2", &item_json("A", "Alpha", &a, "A2"));
        let titles: Vec<String> = scan(&e.manifests()).into_iter().map(|i| i.title).collect();
        assert_eq!(titles, vec!["Alpha".to_string(), "beta".to_string()]);
    }

    #[test]
    fn missing_dir_is_empty() {
        let e = Env::new();
        assert!(scan(&e.manifests()).is_empty());
    }

    #[test]
    fn local_manifest_found_and_missing() {
        let e = Env::new();
        let folder = e.game_folder("Sol");
        write_item(&e.manifests(), "AAA", &item_json("Sol", "Sol Cesto", &folder, "AAA"));
        let item = scan(&e.manifests()).remove(0);
        assert_eq!(local_manifest(&item), None);
        std::fs::create_dir_all(folder.join(".egstore")).unwrap();
        std::fs::write(folder.join(".egstore").join("AAA.manifest"), b"bytes").unwrap();
        assert_eq!(local_manifest(&item), Some(b"bytes".to_vec()));
    }
    // ---- checking files, adding, repairing ----
    use crate::install::manifest::testbuild::{build_binary, sample};


    /// The sample game (app "Tidepool") as Epic would have installed it: every file the right size.
    fn epic_game(e: &Env) -> EpicItem {
        let folder = e.game_folder("Tidepool");
        for f in &sample().files {
            let p = file_path(&folder, &f.filename).unwrap();
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, vec![b'x'; f.size() as usize]).unwrap();
        }
        EpicItem {
            app_name: "Tidepool".into(),
            title: "Tidepool".into(),
            install_path: folder,
            installation_guid: "AAA".into(),
            version: "1.0.0-CL1".into(),
            namespace: "ns".into(),
            catalog_item_id: "cat".into(),
            parent: None,
        }
    }

    #[test]
    fn all_files_present_is_all_good() {
        let e = Env::new();
        let item = epic_game(&e);
        let c = check_files(&item.install_path, &sample());
        assert!(c.all_good());
        assert_eq!(c.good.len(), 3);
        assert_eq!((c.bad_files, c.bad_bytes), (0, 0));
        assert_eq!(c.good[1], (hex::encode([4u8; 20]), "readme.txt".to_string()));
    }

    #[test]
    fn missing_file_is_bad() {
        let e = Env::new();
        let item = epic_game(&e);
        std::fs::remove_file(item.install_path.join("readme.txt")).unwrap();
        let c = check_files(&item.install_path, &sample());
        assert!(!c.all_good());
        assert_eq!((c.bad_files, c.bad_bytes), (1, 24));
        assert_eq!(c.good.len(), 2);
    }

    #[test]
    fn wrong_size_is_bad() {
        let e = Env::new();
        let item = epic_game(&e);
        std::fs::write(item.install_path.join("Binaries").join("Tidepool.exe"), b"short").unwrap();
        let c = check_files(&item.install_path, &sample());
        assert_eq!((c.bad_files, c.bad_bytes), (1, 1200));
    }

    #[test]
    fn unsafe_name_is_bad() {
        let e = Env::new();
        let item = epic_game(&e);
        let mut m = sample();
        m.files[1].filename = "../outside.txt".into();
        let c = check_files(&item.install_path, &m);
        assert_eq!(c.bad_files, 1);
        assert!(c.good.iter().all(|(_, n)| n != "../outside.txt"));
    }

    #[test]
    fn manifest_with_a_build_name_is_used() {
        // Real Epic manifests often name the build ("SugarStaging"), not the app ("Sugar").
        let e = Env::new();
        let mut item = epic_game(&e);
        item.app_name = "Sugar".into();
        assert!(usable_manifest(&item, &build_binary(&sample(), true)).is_some());
    }

    #[test]
    fn bad_manifest_bytes_not_used() {
        let e = Env::new();
        let item = epic_game(&e);
        assert!(usable_manifest(&item, b"\x00\x01 not a manifest").is_none());
    }

    #[test]
    fn import_job_fields() {
        let e = Env::new();
        let item = epic_game(&e);
        let j = import_job(&item, "Tidepool (Library)", &sample(), vec!["https://cdn/base".into()], None);
        assert!(j.imported);
        assert_eq!(j.update_from, None);
        assert_eq!(j.title, "Tidepool (Library)");
        assert_eq!(j.install_path, item.install_path);
        assert_eq!((j.download_size, j.install_size), (900, 1224));
        assert_eq!((j.namespace.as_str(), j.catalog_item_id.as_str()), ("ns", "cat"));
    }

    #[test]
    fn add_installed_writes_record_and_manifest() {
        let e = Env::new();
        let item = epic_game(&e);
        let store = InstallStore::at(e.dir.path().join("data"));
        let job = import_job(&item, "Tidepool", &sample(), vec![], None);
        let game = add_installed(&store, &job, &build_binary(&sample(), true), &sample()).unwrap();
        assert_eq!(game.version, "1.0.0-CL1");
        assert_eq!(game.executable, "Binaries/Tidepool.exe");
        assert_eq!(game.launch_parameters, "-fish");
        assert_eq!(game.install_path, item.install_path);
        assert_eq!(store.installed(), vec![game]);
        assert!(store.installed_manifest("Tidepool").is_ok());
        assert!(store.pending_jobs().is_empty());
    }

    #[test]
    fn save_repair_lists_only_good_files() {
        let e = Env::new();
        let item = epic_game(&e);
        std::fs::remove_file(item.install_path.join("readme.txt")).unwrap();
        let store = InstallStore::at(e.dir.path().join("data"));
        let check = check_files(&item.install_path, &sample());
        let job = import_job(&item, "Tidepool", &sample(), vec![], None);
        save_repair(&store, &job, &build_binary(&sample(), true), &check).unwrap();
        let jobs = store.pending_jobs();
        assert!(jobs[0].imported);
        let names = store.finished_names(&jobs[0]);
        let want: std::collections::HashSet<String> = ["Binaries/Tidepool.exe", "empty.cfg"].iter().map(|s| s.to_string()).collect();
        assert_eq!(names, want);
        assert!(store.installed().is_empty());
    }

}
