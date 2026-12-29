//! Desktop file handling: modal `rfd` dialogs and direct filesystem access.
//!
//! The work is done by the time these return; results still go through the
//! event queue so the UI has a single code path shared with the web build.

use std::path::Path;

use super::{FileEvent, FileIo, SaveMode};

impl FileIo {
    /// Ask for a plan file and read it.
    pub fn open(&self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        else {
            return; // cancelled
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => self.finish(FileEvent::Opened {
                name: file_name(&path),
                path: Some(path),
                text,
            }),
            Err(e) => self.finish(FileEvent::Failed(format!("Failed to open file: {}", e))),
        }
    }

    /// Ask for a second plan file to compare against.  The open plan and its
    /// file location are left alone.
    pub fn open_comparison(&self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        else {
            return; // cancelled
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => self.finish(FileEvent::ComparisonOpened {
                name: file_name(&path),
                text,
            }),
            Err(e) => self.finish(FileEvent::Failed(format!("Failed to open file: {}", e))),
        }
    }

    /// Ask for a file of past years' figures.  The open plan and its file
    /// location are left alone.
    pub fn open_actuals(&self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        else {
            return; // cancelled
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => self.finish(FileEvent::ActualsOpened {
                name: file_name(&path),
                text,
            }),
            Err(e) => self.finish(FileEvent::Failed(format!("Failed to open file: {}", e))),
        }
    }

    /// Ask where to put a report (CSV or HTML, by the name's ending) and
    /// write it.
    pub fn export(&self, suggested_name: &str, text: String) {
        let extension = Path::new(suggested_name)
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("csv")
            .to_string();
        let Some(path) = rfd::FileDialog::new()
            .add_filter(extension.to_uppercase(), &[extension.as_str()])
            .set_file_name(suggested_name)
            .save_file()
        else {
            return; // cancelled
        };
        self.write_export(&path, text);
    }

    fn write_export(&self, path: &Path, text: String) {
        match std::fs::write(path, text) {
            Ok(()) => self.finish(FileEvent::Exported {
                name: file_name(path),
            }),
            Err(e) => self.finish(FileEvent::Failed(format!("Failed to export file: {}", e))),
        }
    }

    /// Write `text` out, prompting for a location when asked to or when the
    /// plan has no file yet.
    pub fn save(&self, mode: SaveMode, current: Option<&Path>, suggested_name: &str, text: String) {
        let path = match (mode, current) {
            (SaveMode::InPlace, Some(path)) => path.to_path_buf(),
            _ => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .set_file_name(suggested_name)
                    .save_file()
                else {
                    return; // cancelled
                };
                path
            }
        };
        match write_safely(&path, &text) {
            Ok(()) => self.finish(FileEvent::Saved {
                name: file_name(&path),
                path: Some(path),
            }),
            Err(e) => self.finish(FileEvent::Failed(format!("Failed to save file: {}", e))),
        }
    }

    /// The desktop build tracks the open file by path, in the app itself
    pub fn forget_current_file(&self) {}
    pub fn accept_opened(&self) {}
    /// Closing the window is intercepted by the app, not the platform
    pub fn set_unsaved(&self, _unsaved: bool) {}
}

/// Write the plan without ever leaving a half-written file in its place:
/// the text goes to a temporary file beside it, the file being replaced is
/// kept as `<name>.bak`, and the temporary file is then renamed into place.
fn write_safely(path: &Path, text: &str) -> std::io::Result<()> {
    let sibling = |suffix: &str| {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        path.with_file_name(name)
    };
    let temporary = sibling(".tmp");
    std::fs::write(&temporary, text)?;
    if path.exists() {
        // best effort: a backup that cannot be made must not stop the save
        let _ = std::fs::copy(path, sibling(".bak"));
    }
    std::fs::rename(&temporary, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

/// Where the unsaved copy of the plan at `path` is kept
fn autosave_path(path: &Path) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".autosave");
    path.with_file_name(name)
}

/// Keep a copy of the unsaved plan beside its file.  The file itself is
/// only ever written by Save.
pub fn autosave(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(autosave_path(path), text)
}

/// The plan was saved (or its edits discarded): the copy is out of date
pub fn clear_autosave(path: &Path) {
    let _ = std::fs::remove_file(autosave_path(path));
}

/// The unsaved copy kept beside `path`, if there is one
pub fn read_autosave(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(autosave_path(path)).ok()?;
    Some(text.trim_start_matches('\u{feff}').to_string())
}

/// The name of an unsaved copy left beside `path` that is newer than it:
/// the app closed with edits that were never saved
pub fn newer_autosave(path: &Path) -> Option<String> {
    let copy = autosave_path(path);
    let copied = std::fs::metadata(&copy).ok()?.modified().ok()?;
    let saved = std::fs::metadata(path).ok()?.modified().ok()?;
    (copied > saved).then(|| file_name(&copy))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// The calendar year, derived from the system clock.  Average Gregorian year
/// length is close enough here — worst case it is off by a day around New
/// Year, and it only seeds the default `yearStart`.
pub fn current_year() -> u32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    1970 + (secs / 31_556_952) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_autosave_sits_beside_the_plan_until_cleared() {
        let dir = std::env::temp_dir().join(format!("fpapp-autosave-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("could not create the temp directory");
        let path = dir.join("plan.json");
        std::fs::write(&path, "saved").unwrap();
        assert_eq!(newer_autosave(&path), None);
        // (file times can be coarse: make sure the copy is the later one)
        std::thread::sleep(std::time::Duration::from_millis(1100));
        autosave(&path, "edited").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "saved");
        assert_eq!(
            newer_autosave(&path),
            Some(String::from("plan.json.autosave"))
        );
        assert_eq!(read_autosave(&path).as_deref(), Some("edited"));
        clear_autosave(&path);
        assert_eq!(newer_autosave(&path), None);
        assert_eq!(read_autosave(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn file_io() -> FileIo {
        FileIo::new(eframe::egui::Context::default())
    }

    /// "Save" over an existing file needs no dialog, so the whole write path is
    /// testable.
    #[test]
    fn saving_in_place_writes_the_file_and_reports_where() {
        let dir = std::env::temp_dir().join(format!("fpapp-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("could not create the temp directory");
        let path = dir.join("plan.json");

        let io = file_io();
        io.save(
            SaveMode::InPlace,
            Some(&path),
            "plan.json",
            String::from("{\"settings\":{}}"),
        );

        assert_eq!(
            std::fs::read_to_string(&path).expect("file was not written"),
            "{\"settings\":{}}"
        );
        match io.next_event() {
            Some(FileEvent::Saved {
                path: Some(saved),
                name,
            }) => {
                assert_eq!(saved, path);
                assert_eq!(name, "plan.json");
            }
            _ => panic!("the save was not reported back to the app"),
        }

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn saving_over_a_file_keeps_the_previous_version_as_a_backup() {
        let dir = std::env::temp_dir().join(format!("fpapp-backup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("could not create the temp directory");
        let path = dir.join("plan.json");
        std::fs::write(&path, "old").unwrap();

        let io = file_io();
        io.save(
            SaveMode::InPlace,
            Some(&path),
            "plan.json",
            String::from("new"),
        );

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(
            std::fs::read_to_string(dir.join("plan.json.bak")).unwrap(),
            "old"
        );
        // nothing temporary is left behind
        assert!(!dir.join("plan.json.tmp").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_export_is_written_and_reported_without_touching_the_plan_file() {
        let dir = std::env::temp_dir().join(format!("fpapp-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("could not create the temp directory");
        let path = dir.join("plan.csv");

        let io = file_io();
        io.write_export(&path, String::from("year,income\n2025,1\n"));

        assert_eq!(
            std::fs::read_to_string(&path).expect("file was not written"),
            "year,income\n2025,1\n"
        );
        match io.next_event() {
            Some(FileEvent::Exported { name }) => assert_eq!(name, "plan.csv"),
            _ => panic!("the export was not reported back to the app"),
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_write_failure_is_reported_rather_than_swallowed() {
        let io = file_io();
        let path = std::env::temp_dir()
            .join("fpapp-no-such-directory")
            .join("plan.json");

        io.save(SaveMode::InPlace, Some(&path), "plan.json", String::new());

        match io.next_event() {
            Some(FileEvent::Failed(message)) => {
                assert!(message.contains("Failed to save file"), "{}", message);
            }
            _ => panic!("a failed write must reach the UI"),
        }
    }
}
