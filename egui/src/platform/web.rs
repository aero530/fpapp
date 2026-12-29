//! Browser file handling.
//!
//! The DOM work lives in `file_io.js` — picking a file, writing one back, and
//! deciding between the File System Access API and the `<input type="file">` /
//! download fallback.  This module only spawns those promises and turns their
//! results into `FileEvent`s.

use std::path::Path;

use wasm_bindgen::prelude::*;

use super::{FileEvent, FileIo, SaveMode};

#[wasm_bindgen(module = "/src/platform/file_io.js")]
extern "C" {
    /// Resolves to `{name, text}`, or null when the user cancelled.  With
    /// `remember` set the file becomes the one "Save" writes back to.
    #[wasm_bindgen(catch, js_name = openJsonFile)]
    async fn open_json_file(remember: bool) -> Result<JsValue, JsValue>;

    /// Stop treating any file as the one "Save" writes back to.
    #[wasm_bindgen(js_name = forgetCurrentFile)]
    fn forget_current_file_js();

    /// The file just picked loaded as a plan: "Save" now writes back to it.
    #[wasm_bindgen(js_name = acceptOpenedFile)]
    fn accept_opened_file_js();

    /// Warn before the page is left while there are unsaved edits.
    #[wasm_bindgen(js_name = setUnsavedChanges)]
    fn set_unsaved_changes_js(unsaved: bool);

    /// Resolves to `{name}`, or null when the user cancelled.
    #[wasm_bindgen(catch, js_name = exportTextFile)]
    async fn export_text_file(suggested_name: String, text: String) -> Result<JsValue, JsValue>;

    /// Resolves to `{name}`, or null when the user cancelled.
    #[wasm_bindgen(catch, js_name = saveJsonFile)]
    async fn save_json_file(
        suggested_name: String,
        text: String,
        in_place: bool,
    ) -> Result<JsValue, JsValue>;
}

impl FileIo {
    /// Ask the user for a plan file and read it.
    pub fn open(&self) {
        self.pick(true, |name, text| FileEvent::Opened {
            path: None,
            name,
            text,
        });
    }

    /// A new plan has no file: the next "Save" must ask where to put it.
    pub fn forget_current_file(&self) {
        forget_current_file_js();
    }

    /// The picked file turned out to be a plan.
    pub fn accept_opened(&self) {
        accept_opened_file_js();
    }

    /// Tell the page whether leaving it would lose edits.
    pub fn set_unsaved(&self, unsaved: bool) {
        set_unsaved_changes_js(unsaved);
    }

    /// Ask for a second plan file to compare against.  The file "Save" writes
    /// back to is left alone.
    pub fn open_comparison(&self) {
        self.pick(false, |name, text| FileEvent::ComparisonOpened {
            name,
            text,
        });
    }

    /// Ask for a file of past years' figures.  The file "Save" writes back to
    /// is left alone.
    pub fn open_actuals(&self) {
        self.pick(false, |name, text| FileEvent::ActualsOpened { name, text });
    }

    /// Ask where to put a CSV report and write it.
    pub fn export(&self, suggested_name: &str, text: String) {
        let io = self.clone();
        let suggested_name = suggested_name.to_owned();
        wasm_bindgen_futures::spawn_local(async move {
            match export_text_file(suggested_name.clone(), text).await {
                Ok(result) if is_nothing(&result) => {} // cancelled
                Ok(result) => io.finish(FileEvent::Exported {
                    name: field(&result, "name").unwrap_or(suggested_name),
                }),
                Err(err) => {
                    io.finish(FileEvent::Failed(format!(
                        "Failed to export file: {}",
                        describe(&err)
                    )));
                }
            }
        });
    }

    /// Ask for a file and report it as `event`.  With `as_plan` set it becomes
    /// the one "Save" writes back to, once it has loaded.
    fn pick(&self, as_plan: bool, event: fn(String, String) -> FileEvent) {
        let io = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match open_json_file(as_plan).await {
                Ok(result) if is_nothing(&result) => {} // cancelled
                Ok(result) => match (field(&result, "name"), field(&result, "text")) {
                    (Some(name), Some(text)) => io.finish(event(name, text)),
                    _ => io.finish(FileEvent::Failed(String::from(
                        "Failed to open file: the browser returned no contents.",
                    ))),
                },
                Err(err) => {
                    io.finish(FileEvent::Failed(format!(
                        "Failed to open file: {}",
                        describe(&err)
                    )));
                }
            }
        });
    }

    /// Write `text` back out to the user's machine.  `current` is always `None`
    /// here — the browser keeps the file's location to itself, so `file_io.js`
    /// tracks the handle instead.
    pub fn save(
        &self,
        mode: SaveMode,
        _current: Option<&Path>,
        suggested_name: &str,
        text: String,
    ) {
        let io = self.clone();
        let suggested_name = suggested_name.to_owned();
        let in_place = mode == SaveMode::InPlace;
        wasm_bindgen_futures::spawn_local(async move {
            match save_json_file(suggested_name.clone(), text, in_place).await {
                Ok(result) if is_nothing(&result) => {} // cancelled
                Ok(result) => io.finish(FileEvent::Saved {
                    path: None,
                    name: field(&result, "name").unwrap_or(suggested_name),
                }),
                Err(err) => {
                    io.finish(FileEvent::Failed(format!(
                        "Failed to save file: {}",
                        describe(&err)
                    )));
                }
            }
        });
    }
}

fn is_nothing(value: &JsValue) -> bool {
    value.is_null() || value.is_undefined()
}

/// A string property of a JS object, if it is there.
fn field(value: &JsValue, key: &str) -> Option<String> {
    js_sys::Reflect::get(value, &JsValue::from_str(key))
        .ok()
        .and_then(|value| value.as_string())
}

/// Best-effort message for a JS exception.
fn describe(err: &JsValue) -> String {
    err.as_string()
        .or_else(|| field(err, "message"))
        .unwrap_or_else(|| String::from("the browser reported an unknown error"))
}

/// The browser build has no file beside the plan to keep a copy in; the
/// page-leave warning covers unsaved edits instead.
pub fn autosave(_path: &std::path::Path, _text: &str) -> std::io::Result<()> {
    Ok(())
}
pub fn clear_autosave(_path: &std::path::Path) {}
pub fn read_autosave(_path: &std::path::Path) -> Option<String> {
    None
}
pub fn newer_autosave(_path: &std::path::Path) -> Option<String> {
    None
}

/// The calendar year, from the browser's clock.
pub fn current_year() -> u32 {
    js_sys::Date::new_0().get_full_year()
}
