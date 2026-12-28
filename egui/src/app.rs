use std::collections::HashMap;
use std::path::PathBuf;

use accounts::{MonteCarloResult, PlotDataSet, YearlyTotals};
use eframe::egui;
use serde_json::Value;

use crate::logger::WarningBuffer;
use crate::platform::{FileEvent, FileIo};

#[derive(Debug, Clone, PartialEq)]
pub enum Page {
    Dashboard,
    Settings,
    Account(String),
}

/// Something the user asked for that would discard unsaved edits, held until
/// they confirm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PendingAction {
    New,
    Open,
    Quit,
}

/// Another plan's results, drawn on the dashboard for comparison
pub struct Comparison {
    /// File name of the compared plan
    pub name: String,
    pub totals: YearlyTotals,
}

pub struct FpApp {
    pub data: Value,
    /// Where the plan lives, when the platform can say.  Always `None` in the
    /// browser, which never hands the page a path.
    pub file_path: Option<PathBuf>,
    /// File name of the open plan, used to seed the next save dialog.
    pub file_name: Option<String>,
    pub selected: Page,
    pub dirty: bool,
    /// The plan has edits that have not been saved to a file.
    pub modified: bool,
    /// The pending re-simulation was caused by loading a plan, not editing it.
    loading: bool,
    /// A discard-my-edits action awaiting confirmation; None when no dialog is open.
    pub pending: Option<PendingAction>,
    /// The user confirmed quitting with unsaved edits, so let the window close.
    allow_close: bool,
    /// egui time at which `dirty` was last set; used to debounce analysis runs.
    dirty_since: Option<f64>,
    pub plot_data: HashMap<String, Vec<PlotDataSet>>,
    pub yearly_totals: Option<YearlyTotals>,
    /// Results of the last variable-return analysis; dropped when the plan
    /// changes, since they no longer describe it.
    pub monte_carlo: Option<MonteCarloResult>,
    /// Social Security benefits worked out from earnings, by account uuid.
    pub ssa_estimates: HashMap<String, accounts::SsaEstimate>,
    /// A second plan to draw alongside this one.
    pub comparison: Option<Comparison>,
    /// Show dashboard amounts with inflation taken out.
    pub real_dollars: bool,
    pub error: Option<String>,
    /// Confirmation of the last file operation, shown in the sidebar when there
    /// is no error to show instead.
    pub status: Option<String>,
    /// Engine warnings (misconfigurations that were worked around) from the
    /// most recent analysis run, shown in the sidebar.
    pub warnings: Vec<String>,
    /// UUID of account awaiting delete confirmation; None when no dialog is open.
    pub confirm_delete: Option<String>,
    /// Shared buffer the logger captures warn-level records into.
    warning_buffer: WarningBuffer,
    /// Pending and completed file dialogs / reads / writes.
    pub file_io: FileIo,
}

/// How long an edit must sit idle before the simulation re-runs.  Keeps a
/// slider drag or fast typing from re-running the full analysis every frame.
const ANALYSIS_DEBOUNCE_SECS: f64 = 0.25;

impl FpApp {
    pub fn new(cc: &eframe::CreationContext<'_>, warning_buffer: WarningBuffer) -> Self {
        Self {
            data: Value::Null,
            file_path: None,
            file_name: None,
            selected: Page::Dashboard,
            dirty: false,
            modified: false,
            loading: false,
            pending: None,
            allow_close: false,
            dirty_since: None,
            plot_data: HashMap::new(),
            yearly_totals: None,
            monte_carlo: None,
            ssa_estimates: HashMap::new(),
            comparison: None,
            real_dollars: false,
            error: None,
            status: None,
            warnings: Vec::new(),
            confirm_delete: None,
            warning_buffer,
            file_io: FileIo::new(cc.egui_ctx.clone()),
        }
    }

    /// A plan was just loaded or created: the re-simulation it triggers is
    /// not an edit, and there is nothing unsaved yet.
    pub fn mark_loaded(&mut self) {
        self.loading = true;
        self.modified = false;
    }

    /// Name to offer in the next save dialog.
    pub fn suggested_file_name(&self) -> String {
        self.file_name
            .clone()
            .unwrap_or_else(|| String::from("plan.json"))
    }

    /// Fold in file operations that have finished since the last frame.
    fn apply_file_events(&mut self) {
        while let Some(event) = self.file_io.next_event() {
            match event {
                FileEvent::Opened { path, name, text } => {
                    match serde_json::from_str::<Value>(&text) {
                        Ok(data) => {
                            self.mark_loaded();
                            self.data = data;
                            self.file_path = path;
                            self.file_name = Some(name);
                            self.selected = Page::Dashboard;
                            self.error = None;
                            self.status = None;
                            self.dirty = true;
                        }
                        Err(e) => {
                            self.error = Some(format!("Failed to parse file: {}", e));
                        }
                    }
                }
                FileEvent::Saved { path, name } => {
                    if path.is_some() {
                        self.file_path = path;
                    }
                    self.modified = false;
                    self.status = Some(format!("Saved {}", name));
                    self.file_name = Some(name);
                    self.error = None;
                }
                FileEvent::ComparisonOpened { name, text } => {
                    let totals = serde_json::from_str::<Value>(&text)
                        .map_err(|e| format!("Failed to parse file: {}", e))
                        .and_then(|data| crate::analyze::run_analysis(&data));
                    // the compared plan's own warnings are not about this plan
                    self.warning_buffer.clear();
                    match totals {
                        Ok((_, totals)) => {
                            self.status = Some(format!("Comparing with {}", name));
                            self.comparison = Some(Comparison { name, totals });
                            self.error = None;
                        }
                        Err(e) => {
                            self.error = Some(format!("Could not compare with {}: {}", name, e));
                        }
                    }
                }
                FileEvent::Exported { name } => {
                    self.status = Some(format!("Exported {}", name));
                    self.error = None;
                }
                FileEvent::Failed(message) => {
                    self.error = Some(message);
                }
            }
        }
    }

    /// Run the variable-return analysis on the plan as it stands.
    pub fn run_monte_carlo(&mut self) {
        match crate::analyze::run_monte_carlo(&self.data) {
            Ok(result) => {
                self.monte_carlo = Some(result);
                self.error = None;
            }
            Err(e) => {
                self.monte_carlo = None;
                self.error = Some(e);
            }
        }
        // per-account warnings repeat for every trial and were already shown
        // by the ordinary projection
        self.warning_buffer.clear();
    }

    /// Offer the year-by-year totals as a CSV file, named after the plan.
    pub fn export_csv(&mut self) {
        let Some(totals) = &self.yearly_totals else {
            return;
        };
        let plan_name = self.suggested_file_name();
        let stem = plan_name.strip_suffix(".json").unwrap_or(&plan_name);
        self.file_io
            .export(&format!("{}.csv", stem), totals.to_csv());
    }

    pub fn run_analysis(&mut self) {
        // (before the warnings are cleared: the run below repeats any these raise)
        self.ssa_estimates = crate::analyze::ssa_estimates(&self.data);
        // Capture only the warnings emitted by this run
        self.warning_buffer.clear();
        // the plan changed, so the last variable-return analysis is stale
        self.monte_carlo = None;
        match crate::analyze::run_analysis(&self.data) {
            Ok((plot_data, totals)) => {
                self.plot_data = plot_data;
                self.yearly_totals = Some(totals);
                self.error = None;
            }
            Err(e) => {
                self.error = Some(e);
                self.plot_data.clear();
                self.yearly_totals = None;
            }
        }
        self.warnings = self.warning_buffer.take();
    }
}

impl eframe::App for FpApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Files opened/saved since the last frame.  Native dialogs are modal so
        // these land immediately; browser pickers report back whenever the user
        // is done with them.
        self.apply_file_events();

        // Debounced analysis: run once the edit has settled and no drag is in
        // progress, rather than on every frame of a slider drag (each run
        // clones + reparses the whole data blob and re-simulates every year).
        if self.dirty {
            // anything that needs re-simulating, other than a load, is an edit
            if !self.loading {
                self.modified = true;
            }
            let now = ui.ctx().input(|i| i.time);
            let since = *self.dirty_since.get_or_insert(now);
            let dragging = ui.ctx().input(|i| i.pointer.any_down());
            // No debounce for the first run after a file is opened (nothing is
            // being dragged/typed then, and waiting just flashes an empty dashboard)
            let first_run = self.yearly_totals.is_none() && self.error.is_none();
            if first_run || (!dragging && now - since >= ANALYSIS_DEBOUNCE_SECS) {
                if !self.data.is_null() {
                    self.run_analysis();
                }
                self.dirty = false;
                self.loading = false;
                self.dirty_since = None;
            } else {
                // make sure a frame arrives to fire the debounced run even if
                // the user stops interacting
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
        } else {
            self.dirty_since = None;
        }

        // Closing the window with unsaved edits asks first (desktop only: a
        // browser tab gives the page no chance to ask)
        if ui.ctx().input(|i| i.viewport().close_requested()) && self.modified && !self.allow_close
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(PendingAction::Quit);
        }

        if let Some(action) = self.pending {
            let mut discard = false;
            let mut cancel = false;
            egui::Window::new("Unsaved Changes")
                .collapsible(false)
                .resizable(false)
                .movable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(300.0);
                    ui.label("This plan has changes that have not been saved.");
                    ui.label(match action {
                        PendingAction::New => "Starting a new plan will discard them.",
                        PendingAction::Open => "Opening another plan will discard them.",
                        PendingAction::Quit => "Closing the app will discard them.",
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button(
                                egui::RichText::new("Discard Changes")
                                    .color(egui::Color32::from_rgb(200, 60, 60)),
                            )
                            .clicked()
                        {
                            discard = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                self.pending = None;
            } else if discard {
                self.pending = None;
                match action {
                    PendingAction::New => crate::nav::new_file(self),
                    // the plan is only replaced once a file is actually picked
                    PendingAction::Open => crate::nav::open_file(self),
                    PendingAction::Quit => {
                        self.allow_close = true;
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }

        // If the user navigated away from the account pending deletion, cancel the dialog
        if let Some(uuid) = &self.confirm_delete
            && self.selected != Page::Account(uuid.clone())
        {
            self.confirm_delete = None;
        }

        // Delete confirmation modal — shown before panels so it overlays everything
        if let Some(pending_uuid) = self.confirm_delete.clone() {
            let pending_name = self.data["accounts"][pending_uuid.as_str()]["name"]
                .as_str()
                .unwrap_or("this account")
                .to_string();
            let mut confirmed = false;
            let mut cancelled = false;
            egui::Window::new("Delete Account")
                .collapsible(false)
                .resizable(false)
                .movable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(280.0);
                    ui.label(format!("Delete \"{}\"?", pending_name));
                    ui.label("This cannot be undone.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button(
                                egui::RichText::new("Delete")
                                    .color(egui::Color32::from_rgb(200, 60, 60)),
                            )
                            .clicked()
                        {
                            confirmed = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancelled = true;
                        }
                    });
                });
            if cancelled {
                self.confirm_delete = None;
            } else if confirmed {
                if let Some(accounts) = self.data["accounts"].as_object_mut() {
                    accounts.remove(&pending_uuid);
                    for (_, acct) in accounts.iter_mut() {
                        if acct["incomeLink"].as_str() == Some(pending_uuid.as_str()) {
                            acct["incomeLink"] = Value::Null;
                        }
                        if acct["spouseLink"].as_str() == Some(pending_uuid.as_str()) {
                            acct["spouseLink"] = Value::Null;
                        }
                        // a Social Security estimate no longer counts it
                        if let Some(counted) = acct["earningsAccounts"].as_array_mut() {
                            counted.retain(|uuid| uuid.as_str() != Some(pending_uuid.as_str()));
                        }
                        // a conversion into the deleted account has nowhere to go
                        if acct["conversion"]["to"].as_str() == Some(pending_uuid.as_str()) {
                            acct["conversion"] = Value::Null;
                        }
                    }
                    // the cash rules may name the deleted account too
                    let cash = &mut self.data["settings"]["cash"];
                    if cash["sweepTo"].as_str() == Some(pending_uuid.as_str()) {
                        cash["sweepTo"] = Value::Null;
                    }
                    if let Some(order) = cash["shortfallOrder"].as_array_mut() {
                        order.retain(|id| id.as_str() != Some(pending_uuid.as_str()));
                    }
                    self.confirm_delete = None;
                    self.selected = Page::Dashboard;
                    self.dirty = true;
                } else {
                    self.confirm_delete = None;
                    self.error = Some(String::from("Delete failed: account data is malformed."));
                }
            }
        }

        crate::nav::show_nav(self, ui);

        let page = self.selected.clone();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 0,
                        top: 8,
                        bottom: 8,
                    }),
            )
            .show(ui, |ui| {
                if self.data.is_null() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(120.0);
                        ui.heading("Financial Planner");
                        ui.add_space(16.0);
                        ui.label("Start a new plan or open an existing data file.");
                        ui.add_space(12.0);
                        if ui.button("New Plan...").clicked() {
                            crate::nav::new_file(self);
                        }
                        ui.add_space(4.0);
                        if ui.button("Open File...").clicked() {
                            crate::nav::open_file(self);
                        }
                    });
                    return;
                }

                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 0,
                            right: 16,
                            top: 0,
                            bottom: 0,
                        })
                        .show(ui, |ui| match &page {
                            Page::Dashboard => crate::dashboard::show(self, ui),
                            Page::Settings => crate::settings_view::show(self, ui),
                            Page::Account(uuid) => {
                                let uuid = uuid.clone();
                                crate::forms::show_account(self, ui, &uuid);
                            }
                        });
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app driven through a real frame loop, so file events go through the
    /// same path they do in the running app (native dialogs or browser pickers).
    fn harness() -> egui_kittest::Harness<'static, FpApp> {
        egui_kittest::Harness::builder().build_eframe(|cc| FpApp::new(cc, WarningBuffer::default()))
    }

    fn sample_plan() -> String {
        std::fs::read_to_string("../examples/sample_plan.json")
            .expect("could not read examples/sample_plan.json")
    }

    #[test]
    fn opened_file_loads_the_plan_and_analyses_it() {
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Opened {
            path: None,
            name: String::from("sample_plan.json"),
            text: sample_plan(),
        });
        harness.run();

        let app = harness.state();
        assert!(app.error.is_none(), "unexpected error: {:?}", app.error);
        assert!(
            app.yearly_totals.is_some(),
            "analysis did not run after the file was opened"
        );
        assert_eq!(app.selected, Page::Dashboard);
        // the name is what the next save dialog offers
        assert_eq!(app.suggested_file_name(), "sample_plan.json");
    }

    #[test]
    fn edits_are_tracked_and_guarded_until_saved() {
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Opened {
            path: None,
            name: String::from("sample_plan.json"),
            text: sample_plan(),
        });
        harness.run();
        // loading a plan is not an edit
        assert!(!harness.state().modified);

        // an edit marks the plan as modified ...
        harness.state_mut().data["settings"]["ageRetire"] = serde_json::json!(60);
        harness.state_mut().dirty = true;
        harness.run();
        assert!(harness.state().modified);

        // ... so "New" asks before discarding it
        crate::nav::request_new(harness.state_mut());
        assert_eq!(harness.state().pending, Some(PendingAction::New));
        assert_eq!(harness.state().data["settings"]["ageRetire"], 60);

        // and a save clears the flag, after which "New" goes straight through
        harness.state_mut().pending = None;
        harness.state().file_io.inject(FileEvent::Saved {
            path: None,
            name: String::from("sample_plan.json"),
        });
        harness.run();
        assert!(!harness.state().modified);
        crate::nav::request_new(harness.state_mut());
        assert_eq!(harness.state().pending, None);
        assert!(
            harness.state().data["accounts"]
                .as_object()
                .is_some_and(|accounts| accounts.is_empty())
        );
    }

    #[test]
    fn a_comparison_plan_is_analysed_without_replacing_the_open_plan() {
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Opened {
            path: None,
            name: String::from("sample_plan.json"),
            text: sample_plan(),
        });
        harness.run();

        // the same plan with a later retirement
        let mut other: Value = serde_json::from_str(&sample_plan()).unwrap();
        other["settings"]["ageRetire"] = serde_json::json!(70);
        harness.state().file_io.inject(FileEvent::ComparisonOpened {
            name: String::from("retire_at_70.json"),
            text: other.to_string(),
        });
        harness.run();

        let app = harness.state();
        assert!(app.error.is_none(), "unexpected error: {:?}", app.error);
        let comparison = app.comparison.as_ref().expect("no comparison stored");
        assert_eq!(comparison.name, "retire_at_70.json");
        // the open plan is untouched: same file, same settings, nothing unsaved
        assert_eq!(app.suggested_file_name(), "sample_plan.json");
        assert_eq!(app.data["settings"]["ageRetire"], 65);
        assert!(!app.modified);
        // and the two projections really differ
        let end = app.yearly_totals.as_ref().unwrap().summary();
        assert_ne!(end.end_net_worth, comparison.totals.summary().end_net_worth);
    }

    #[test]
    fn a_broken_comparison_file_is_reported_and_ignored() {
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::ComparisonOpened {
            name: String::from("notes.json"),
            text: String::from("not a plan"),
        });
        harness.run();
        let app = harness.state();
        assert!(app.comparison.is_none());
        assert!(
            app.error
                .as_deref()
                .unwrap_or_default()
                .contains("notes.json")
        );
    }

    #[test]
    fn monte_carlo_results_are_dropped_when_the_plan_changes() {
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Opened {
            path: None,
            name: String::from("sample_plan.json"),
            text: sample_plan(),
        });
        harness.run();
        harness.state_mut().data["settings"]["monteCarlo"] =
            serde_json::json!({ "trials": 20, "volatilityRatio": 2.0 });
        harness.state_mut().run_monte_carlo();
        let result = harness.state().monte_carlo.clone().expect("no result");
        assert_eq!(result.trials, 20);
        assert!((0.0..=1.0).contains(&result.success_rate));

        harness.state_mut().data["settings"]["ageRetire"] = serde_json::json!(60);
        harness.state_mut().dirty = true;
        harness.run();
        assert!(harness.state().monte_carlo.is_none());
    }

    #[test]
    fn every_page_renders_without_changing_the_plan() {
        // Draw the settings page and every account's form (all account
        // types, with a spouse, a claiming age and linked accounts in play).
        // Merely looking at a page must never edit the plan.
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Opened {
            path: None,
            name: String::from("sample_plan.json"),
            text: sample_plan(),
        });
        harness.run();
        // settings written by an older version gain their defaults on the
        // settings page; start from a plan that already has them
        let before = harness.state().data.clone();
        let uuids: Vec<String> = before["accounts"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let mut pages = vec![Page::Settings, Page::Dashboard];
        pages.extend(uuids.into_iter().map(Page::Account));
        for page in pages {
            harness.state_mut().selected = page.clone();
            harness.run();
            assert!(harness.state().error.is_none(), "{page:?}");
            assert_eq!(harness.state().data, before, "{page:?} edited the plan");
            assert!(!harness.state().modified, "{page:?}");
        }
    }

    #[test]
    fn an_export_is_confirmed_in_the_sidebar() {
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Exported {
            name: String::from("plan.csv"),
        });
        harness.run();
        assert_eq!(harness.state().status.as_deref(), Some("Exported plan.csv"));
    }

    #[test]
    fn opening_a_non_plan_reports_a_parse_error() {
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Opened {
            path: None,
            name: String::from("notes.json"),
            text: String::from("this is not a plan"),
        });
        harness.run();

        let app = harness.state();
        assert!(
            app.error.as_deref().unwrap_or_default().contains("parse"),
            "expected a parse error, got {:?}",
            app.error
        );
        assert!(app.data.is_null(), "the open plan should be left alone");
    }

    #[test]
    fn a_completed_save_is_confirmed_in_the_sidebar() {
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Saved {
            path: None,
            name: String::from("retirement.json"),
        });
        harness.run();

        let app = harness.state();
        assert_eq!(app.status.as_deref(), Some("Saved retirement.json"));
        // and the name carries into the next save
        assert_eq!(app.suggested_file_name(), "retirement.json");
    }

    #[test]
    fn a_failed_dialog_surfaces_as_an_error() {
        let mut harness = harness();
        harness
            .state()
            .file_io
            .inject(FileEvent::Failed(String::from("Failed to save file: nope")));
        harness.run();

        assert_eq!(
            harness.state().error.as_deref(),
            Some("Failed to save file: nope")
        );
    }
}
