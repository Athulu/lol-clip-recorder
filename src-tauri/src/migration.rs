//! Jednorazowe przeniesienie nagrań ze starego układu (`match_<id>.*` i `clips\`) do
//! folderów `<dzień>\<godzina> <postać>\`.
//!
//! Pliki są tylko przenoszone w obrębie folderu nagrań. Nic nie jest kasowane ani nadpisywane.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::library::{
    folder_candidates, folder_names, legacy_id, read_metadata, MatchFiles, LEGACY_CLIPS_DIR,
};

const LOG_FILE: &str = "migracja.txt";
/// Plik z `id` meczu, którego przenoszenie trwa. Pozwala dokończyć je po przerwaniu.
const MARKER: &str = "przenoszenie.txt";

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// Liczba przeniesionych meczów.
    pub moved: usize,
    /// Mecze, które zostały w starym układzie, z powodem.
    pub failed: Vec<(String, String)>,
    /// Pliki starego układu bez danych meczu. Zostają na miejscu.
    pub left: Vec<String>,
}

/// Przenosi mecze ze starego układu. Wolno wywołać tylko wtedy, gdy nic nie jest nagrywane.
pub fn migrate(root: &Path) -> Report {
    let mut report = Report::default();
    for name in file_names(root) {
        let Some(id) = legacy_id(&name) else { continue };
        match migrate_match(root, id) {
            Ok(true) => report.moved += 1,
            Ok(false) => {}
            Err(err) => report.failed.push((name.clone(), err.to_string())),
        }
    }
    // Udaje się tylko wtedy, gdy folder jest pusty.
    let clips = root.join(LEGACY_CLIPS_DIR);
    let _ = fs::remove_dir(&clips);

    let failed = |name: &str| {
        let ids = report.failed.iter().filter_map(|(file, _)| legacy_id(file));
        ids.into_iter().any(|id| name.contains(id))
    };
    let videos = file_names(root)
        .into_iter()
        .filter(|name| name.starts_with("match_"));
    let clips = file_names(&clips)
        .into_iter()
        .map(|name| format!("{LEGACY_CLIPS_DIR}\\{name}"));
    let left: Vec<String> = videos.chain(clips).filter(|name| !failed(name)).collect();
    report.left = left;
    report
}

fn file_names(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

/// `false` oznacza, że nie ma czego przenosić: brakuje nagrania lub dane są uszkodzone.
fn migrate_match(root: &Path, id: &str) -> io::Result<bool> {
    let Ok(old) = MatchFiles::new(root, id) else {
        return Ok(false);
    };
    let Some(metadata) = read_metadata(&old.metadata) else {
        return Ok(false);
    };
    let (day, name) = folder_names(&metadata.created_at, &metadata.champion);
    let day = root.join(day);
    let target = folder_candidates(&day, &name)
        .map(|folder| MatchFiles::in_folder(&folder))
        .find(|files| !files.video.with_file_name("").exists() || is_marked(files, id));
    let Some(new) = target else { return Ok(false) };
    if !old.video.is_file() && !new.video.is_file() {
        return Ok(false);
    }

    let marker = new.data_dir().join(MARKER);
    fs::create_dir_all(new.data_dir())?;
    fs::write(&marker, id)?;

    let mut plan = vec![
        (old.video, new.video.clone()),
        (old.thumbnail, new.thumbnail.clone()),
    ];
    let prefix = format!("clip_{id}_");
    for name in file_names(&old.clips) {
        if let Some(rest) = name.strip_prefix(&prefix) {
            plan.push((old.clips.join(&name), new.clips.join(rest)));
        }
    }
    // Dane są ostatnie: dopóki leżą w starym miejscu, kolejny start dokończy przenoszenie.
    plan.push((old.metadata, new.metadata.clone()));

    let mut done: Vec<&(PathBuf, PathBuf)> = Vec::new();
    for step in &plan {
        match move_file(&step.0, &step.1) {
            Ok(true) => done.push(step),
            Ok(false) => {}
            Err(err) => {
                // Mecz wraca w całości, aby nadal był widoczny w historii.
                for (from, to) in done.into_iter().rev() {
                    let _ = fs::rename(to, from);
                }
                let _ = fs::remove_file(&marker);
                new.remove_empty_folders();
                return Err(err);
            }
        }
    }
    let _ = fs::remove_file(&marker);
    // Brak wpisu w dzienniku nie jest powodem, aby cofać udane przeniesienie.
    let _ = write_log(root, &plan);
    Ok(true)
}

fn is_marked(files: &MatchFiles, id: &str) -> bool {
    fs::read_to_string(files.data_dir().join(MARKER)).is_ok_and(|text| text == id)
}

/// `false`, gdy pliku nie ma, bo nie istniał albo został przeniesiony przed przerwaniem.
fn move_file(from: &Path, to: &Path) -> io::Result<bool> {
    if !from.is_file() {
        return Ok(false);
    }
    // `fs::rename` zastąpiłoby istniejący plik.
    if to.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            to.display().to_string(),
        ));
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(from, to)?;
    Ok(true)
}

fn write_log(root: &Path, plan: &[(PathBuf, PathBuf)]) -> io::Result<()> {
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join(LOG_FILE))?;
    let relative = |path: &Path| {
        path.strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string()
    };
    for (from, to) in plan.iter().filter(|(_, to)| to.exists()) {
        writeln!(log, "{} → {}", relative(from), relative(to))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{list_matches, save_metadata};
    use crate::models::MatchMetadata;
    use std::os::windows::fs::OpenOptionsExt;
    use tempfile::{tempdir, TempDir};

    fn add_old(root: &Path, id: &str) -> MatchFiles {
        let files = MatchFiles::new(root, id).unwrap();
        fs::write(&files.video, format!("wideo {id}")).unwrap();
        fs::write(&files.thumbnail, "obraz").unwrap();
        let metadata = MatchMetadata {
            champion: "Dr Mundo".to_string(),
            created_at: "2026-12-19T19:02:55Z".to_string(),
            ..MatchMetadata::default()
        };
        // Stary `id` w pliku jest ważny: w nowym układzie to on wskazuje mecz.
        let metadata = MatchMetadata {
            id: id.to_string(),
            ..metadata
        };
        save_metadata(&files.metadata, &metadata).unwrap();
        files
    }

    fn add_clip(root: &Path, name: &str) {
        fs::create_dir_all(root.join(LEGACY_CLIPS_DIR)).unwrap();
        fs::write(root.join(LEGACY_CLIPS_DIR).join(name), "klip").unwrap();
    }

    fn folder_of(dir: &TempDir, id: &str) -> PathBuf {
        let matches = list_matches(dir.path()).unwrap();
        let found = matches.iter().find(|m| m.id == id).unwrap();
        Path::new(&found.video_path).parent().unwrap().to_path_buf()
    }

    #[test]
    fn everything_lands_in_match_folder() {
        let dir = tempdir().unwrap();
        add_old(dir.path(), "20261219-190255");
        add_clip(dir.path(), "clip_20261219-190255_02m10s-02m40s.mp4");
        add_clip(dir.path(), "clip_20261219-190255_02m10s-02m40s_2.mp4");

        let report = migrate(dir.path());

        assert_eq!(
            report,
            Report {
                moved: 1,
                ..Report::default()
            }
        );
        let folder = folder_of(&dir, "20261219-190255");
        assert!(folder.ends_with(folder.file_name().unwrap()));
        assert_eq!(
            fs::read_to_string(folder.join("mecz.mkv")).unwrap(),
            "wideo 20261219-190255"
        );
        for file in [
            r"dane\mecz.json",
            r"dane\miniatura.jpg",
            r"klipy\02m10s-02m40s.mp4",
            r"klipy\02m10s-02m40s_2.mp4",
        ] {
            assert!(folder.join(file).is_file(), "{file}");
        }
        assert!(!folder.join("dane").join(MARKER).exists());
        // Zostają folder dnia i dziennik.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
        let log = fs::read_to_string(dir.path().join(LOG_FILE)).unwrap();
        assert_eq!(log.lines().count(), 5, "{log}");

        assert_eq!(migrate(dir.path()), Report::default());
    }

    #[test]
    fn interrupted_migration_is_finished() {
        let dir = tempdir().unwrap();
        let old = add_old(dir.path(), "1");
        let (day, name) = folder_names("2026-12-19T19:02:55Z", "Dr Mundo");
        let new = MatchFiles::in_folder(&dir.path().join(day).join(name));
        fs::create_dir_all(new.data_dir()).unwrap();
        fs::write(new.data_dir().join(MARKER), "1").unwrap();
        fs::rename(&old.video, &new.video).unwrap();

        assert_eq!(migrate(dir.path()).moved, 1);
        assert_eq!(folder_of(&dir, "1"), new.video.parent().unwrap());
        assert!(new.thumbnail.is_file());
    }

    #[test]
    fn same_names_do_not_overwrite_each_other() {
        let dir = tempdir().unwrap();
        add_old(dir.path(), "1");
        add_old(dir.path(), "2");
        assert_eq!(migrate(dir.path()).moved, 2);
        for id in ["1", "2"] {
            let video = folder_of(&dir, id).join("mecz.mkv");
            assert_eq!(fs::read_to_string(video).unwrap(), format!("wideo {id}"));
        }
    }

    #[test]
    fn files_without_match_data_stay() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("match_awaria.mkv"), "wideo").unwrap();
        let damaged = add_old(dir.path(), "zly");
        fs::write(&damaged.metadata, "{").unwrap();
        add_clip(dir.path(), "clip_brak_00m01s-00m05s.mp4");

        let report = migrate(dir.path());

        assert_eq!((report.moved, report.failed.len()), (0, 0));
        assert_eq!(report.left.len(), 5, "{report:?}");
        assert!(dir.path().join("match_awaria.mkv").exists());
        assert!(dir
            .path()
            .join(r"clips\clip_brak_00m01s-00m05s.mp4")
            .exists());
    }

    #[test]
    fn locked_file_leaves_match_in_old_layout() {
        let dir = tempdir().unwrap();
        let locked = add_old(dir.path(), "1");
        add_old(dir.path(), "2");
        // Miniaturka jest druga w kolejności, więc nagranie musi wrócić na miejsce.
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&locked.thumbnail)
            .unwrap();

        let report = migrate(dir.path());

        assert_eq!((report.moved, report.failed.len()), (1, 1));
        assert!(report.left.is_empty(), "{report:?}");
        assert!(locked.video.is_file());
        assert_eq!(list_matches(dir.path()).unwrap().len(), 2);

        drop(lock);
        assert_eq!(migrate(dir.path()).moved, 1);
        assert_eq!(list_matches(dir.path()).unwrap().len(), 2);
    }
}
