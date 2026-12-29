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
    CashFlow,
    Checks,
    YearlyUpdate,
    ImportActuals,
    Figures,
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
    /// The compared plan's own settings: its start year and inflation are
    /// what take inflation out of its figures
    pub settings: Value,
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
    /// Past years' figures opened on the Import Actuals page.
    pub actuals: Option<crate::actuals::Actuals>,
    /// Show dashboard amounts with inflation taken out.
    pub real_dollars: bool,
    /// Why the last analysis failed, if it did
    pub error: Option<String>,
    /// Why the last file operation failed, if it did.  Kept apart from the
    /// analysis error so neither wipes the other.
    pub file_error: Option<String>,
    /// Whether the browser has been told there are unsaved edits
    unsaved_reported: bool,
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
    /// The year the Cash Flow page is showing
    pub cashflow_year: u32,
    /// Answers from the last goal-seek run; dropped when the plan changes
    pub goal_answers: Option<crate::whatif::GoalAnswers>,
    /// Results of the plan's scenarios, re-run with every analysis
    pub scenarios: Vec<crate::whatif::ScenarioResult>,
    /// The last claiming-age comparison and the account it was for
    pub claim_rows: Option<(String, Vec<crate::whatif::ClaimRow>)>,
    /// Text pasted into the Social Security statement import box
    pub statement_text: String,
    /// Earlier states of the plan, most recent last
    undo: Vec<Value>,
    /// States undone, most recently undone last
    redo: Vec<Value>,
    /// The plan as of the last settled edit: what the next edit undoes to
    snapshot: Value,
    /// The pending re-simulation was caused by Undo or Redo, not an edit
    history_step: bool,
    /// egui time of the last autosave
    last_autosave: f64,
    /// A copy of unsaved edits newer than the open file is waiting beside it
    pub autosave_waiting: bool,
    /// List closed accounts in the sidebar
    pub show_closed: bool,
    /// The account chosen to roll the open account into
    pub rollover_target: Option<String>,
    /// The last comparison of both claiming ages, and the account it was for
    pub claim_grid: Option<(String, crate::whatif::ClaimGrid)>,
}

/// How many steps back Undo can go
const UNDO_DEPTH: usize = 100;

/// Seconds between copies of an unsaved plan written beside its file
const AUTOSAVE_SECS: f64 = 120.0;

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
            actuals: None,
            real_dollars: false,
            error: None,
            file_error: None,
            unsaved_reported: false,
            status: None,
            warnings: Vec::new(),
            confirm_delete: None,
            warning_buffer,
            file_io: FileIo::new(cc.egui_ctx.clone()),
            cashflow_year: 0,
            goal_answers: None,
            scenarios: Vec::new(),
            claim_rows: None,
            statement_text: String::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            snapshot: Value::Null,
            history_step: false,
            last_autosave: 0.0,
            autosave_waiting: false,
            show_closed: false,
            rollover_target: None,
            claim_grid: None,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// Go back to the plan as it was before the last edit
    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.data, previous));
            self.after_history_step();
        }
    }
    /// Put back the edit Undo last took away
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.data, next));
            self.after_history_step();
        }
    }
    fn after_history_step(&mut self) {
        self.history_step = true;
        self.dirty = true;
        // the account being looked at may not exist in this state
        if let Page::Account(uuid) = &self.selected
            && !self.data["accounts"][uuid.as_str()].is_object()
        {
            self.selected = Page::Dashboard;
        }
    }
    /// Keep the undo history in step with an edit that has just settled
    fn record_history(&mut self) {
        if self.loading || self.snapshot.is_null() {
            // a different plan: its history starts here
            self.undo.clear();
            self.redo.clear();
        } else if !self.history_step && self.snapshot != self.data {
            self.undo.push(std::mem::take(&mut self.snapshot));
            if self.undo.len() > UNDO_DEPTH {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.history_step = false;
        self.snapshot = self.data.clone();
    }

    /// Search for the answers to the goal-seek questions
    pub fn run_goal_seek(&mut self) {
        self.goal_answers = Some(crate::whatif::goal_seek(&self.data));
        // the trial runs repeat warnings the projection already gave
        self.warning_buffer.clear();
    }

    /// Compare claiming ages for one Social Security account
    pub fn run_claiming_comparison(&mut self, uuid: &str) {
        match crate::whatif::claiming_comparison(&self.data, uuid) {
            Ok(rows) => self.claim_rows = Some((uuid.to_string(), rows)),
            Err(e) => {
                self.claim_rows = None;
                self.error = Some(e);
            }
        }
        self.warning_buffer.clear();
    }

    /// Compare every pair of claiming ages for a couple's two benefits
    pub fn run_claiming_grid(&mut self, uuid: &str, spouse_uuid: &str) {
        match crate::whatif::claiming_grid(&self.data, uuid, spouse_uuid) {
            Ok(grid) => self.claim_grid = Some((uuid.to_string(), grid)),
            Err(e) => {
                self.claim_grid = None;
                self.error = Some(e);
            }
        }
        self.warning_buffer.clear();
    }

    /// Load the unsaved edits kept beside the open file.  They become
    /// unsaved edits again: the file changes only on Save, and Undo goes
    /// back to the plan as it was opened.
    pub fn restore_autosave(&mut self) {
        let Some(path) = self.file_path.clone() else {
            return;
        };
        match crate::platform::read_autosave(&path)
            .ok_or_else(|| String::from("the copy could not be read"))
            .and_then(|text| parse_plan(&text))
        {
            Ok(data) => {
                self.data = data;
                self.dirty = true;
                self.autosave_waiting = false;
                self.status = Some(String::from(
                    "Restored the unsaved edits. Save to keep them, or Undo to go back.",
                ));
                self.file_error = None;
            }
            Err(e) => {
                self.file_error = Some(format!("Could not restore the unsaved edits: {}", e));
            }
        }
    }

    /// Throw away the unsaved edits kept beside the open file
    pub fn discard_autosave(&mut self) {
        if let Some(path) = &self.file_path {
            crate::platform::clear_autosave(path);
        }
        self.autosave_waiting = false;
        self.status = None;
    }

    /// Offer the printable report as a web page, named after the plan.
    pub fn export_report(&mut self) {
        let Some(totals) = &self.yearly_totals else {
            return;
        };
        let plan_name = self.suggested_file_name();
        let stem = plan_name.strip_suffix(".json").unwrap_or(&plan_name);
        let html =
            crate::report::build(stem, &self.data, totals, &self.warnings, self.real_dollars);
        self.file_io.export(&format!("{}_report.html", stem), html);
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
                    match parse_plan(&text) {
                        Ok(data) => {
                            self.mark_loaded();
                            self.data = data;
                            self.file_path = path;
                            self.file_name = Some(name);
                            self.selected = Page::Dashboard;
                            self.error = None;
                            self.file_error = None;
                            self.status = None;
                            // results for the plan that was open say nothing
                            // about this one
                            self.comparison = None;
                            self.dirty = true;
                            // only now is this the file "Save" writes back to
                            self.file_io.accept_opened();
                            // edits from a session that ended without saving
                            self.autosave_waiting = self
                                .file_path
                                .as_deref()
                                .and_then(crate::platform::newer_autosave)
                                .is_some();
                        }
                        Err(e) => {
                            self.file_error = Some(format!("Could not open {}: {}", name, e));
                        }
                    }
                }
                FileEvent::Saved { path, name } => {
                    if path.is_some() {
                        self.file_path = path;
                    }
                    self.modified = false;
                    if let Some(path) = &self.file_path {
                        crate::platform::clear_autosave(path);
                    }
                    self.autosave_waiting = false;
                    self.status = Some(format!("Saved {}", name));
                    self.file_name = Some(name);
                    self.file_error = None;
                }
                FileEvent::ComparisonOpened { name, text } => {
                    let totals = parse_plan(&text).and_then(|data| {
                        crate::analyze::run_analysis(&data).map(|(_, totals)| (data, totals))
                    });
                    // the compared plan's own warnings are not about this plan
                    self.warning_buffer.clear();
                    match totals {
                        Ok((data, totals)) => {
                            self.status = Some(format!("Comparing with {}", name));
                            self.comparison = Some(Comparison {
                                name,
                                totals,
                                settings: data["settings"].clone(),
                            });
                            self.file_error = None;
                        }
                        Err(e) => {
                            self.file_error =
                                Some(format!("Could not compare with {}: {}", name, e));
                        }
                    }
                }
                FileEvent::ActualsOpened { name, text } => {
                    match crate::actuals::parse(&name, &text) {
                        Ok(actuals) => {
                            self.actuals = Some(actuals);
                            self.status = None;
                            self.file_error = None;
                        }
                        Err(e) => {
                            self.file_error = Some(format!("Could not read {}: {}.", name, e));
                        }
                    }
                }
                FileEvent::Exported { name } => {
                    self.status = Some(format!("Exported {}", name));
                    self.file_error = None;
                }
                FileEvent::Failed(message) => {
                    self.file_error = Some(message);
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
        // the file matches what the charts show, and its name says which
        let (suffix, text) = if self.real_dollars {
            let deflator = crate::dashboard::Deflator::new(&self.data["settings"], true);
            (
                "_todays_dollars",
                totals.to_csv_with(|year, value| deflator.apply(year, value)),
            )
        } else {
            ("", totals.to_csv())
        };
        self.file_io
            .export(&format!("{}{}.csv", stem, suffix), text);
    }

    pub fn run_analysis(&mut self) {
        // (before the warnings are cleared: the run below repeats any these raise)
        self.ssa_estimates = crate::analyze::ssa_estimates(&self.data);
        // Capture only the warnings emitted by this run
        self.warning_buffer.clear();
        // the plan changed, so the last variable-return analysis is stale
        self.monte_carlo = None;
        self.goal_answers = None;
        self.claim_rows = None;
        self.claim_grid = None;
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
        // each scenario is the plan again with its changes; their warnings
        // are about those copies, not the plan
        self.scenarios = crate::whatif::run_scenarios(&self.data);
        self.warning_buffer.clear();
    }
}

/// Read a plan file's text.  Anything that is not a plan is turned away
/// here: the rest of the app indexes into `settings` and each account, and
/// would otherwise panic on (or write itself into) some other JSON file.
pub fn parse_plan(text: &str) -> Result<Value, String> {
    // editors on Windows often put a byte-order mark first
    let text = text.trim_start_matches('\u{feff}');
    let mut data: Value =
        serde_json::from_str(text).map_err(|e| format!("it is not valid JSON ({})", e))?;
    if !data.is_object() || !data["settings"].is_object() {
        return Err(String::from("it is not a plan file (it has no settings)"));
    }
    match data.get("accounts") {
        Some(accounts) if accounts.is_object() => {
            if accounts
                .as_object()
                .is_some_and(|map| map.values().any(|account| !account.is_object()))
            {
                return Err(String::from(
                    "it is not a plan file (an account is malformed)",
                ));
            }
        }
        Some(Value::Null) | None => data["accounts"] = serde_json::json!({}),
        Some(_) => {
            return Err(String::from(
                "it is not a plan file (its accounts are malformed)",
            ));
        }
    }
    Ok(data)
}

impl eframe::App for FpApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Files opened/saved since the last frame.  Native dialogs are modal so
        // these land immediately; browser pickers report back whenever the user
        // is done with them.
        self.apply_file_events();

        // Undo / redo, unless a text box has the keyboard (it has its own)
        if !ui.ctx().egui_wants_keyboard_input() {
            let (undo, redo) = ui.ctx().input_mut(|input| {
                let redo = input.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::Z,
                ) || input.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
                (
                    input.consume_key(egui::Modifiers::COMMAND, egui::Key::Z),
                    redo,
                )
            });
            if redo {
                self.redo();
            } else if undo {
                self.undo();
            }
        }

        // Debounced analysis: run once the edit has settled and no drag is in
        // progress, rather than on every frame of a slider drag (each run
        // clones + reparses the whole data blob and re-simulates every year).
        if self.dirty {
            // anything that needs re-simulating, other than a load, is an
            // edit.  Flagged once, when the edit arrives: flagging it on every
            // waiting frame would undo a save made in the meantime.
            if !self.loading && self.dirty_since.is_none() {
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
                    self.record_history();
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

        // Keep a copy of unsaved edits beside the plan's file, so a crash or
        // power cut does not lose them.  The file itself is only written by Save.
        if self.modified
            && !self.autosave_waiting
            && let Some(path) = &self.file_path
        {
            let now = ui.ctx().input(|i| i.time);
            if now - self.last_autosave >= AUTOSAVE_SECS {
                self.last_autosave = now;
                if let Ok(json) =
                    serde_json::to_string_pretty(&crate::analyze::with_defaults(&self.data))
                {
                    let _ = crate::platform::autosave(path, &json);
                }
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(30));
        }

        // The browser asks before leaving the page while this is set
        if self.modified != self.unsaved_reported {
            self.file_io.set_unsaved(self.modified);
            self.unsaved_reported = self.modified;
        }

        // Closing the window with unsaved edits asks first (the browser
        // build relies on the page-leave warning above instead)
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
                    crate::analyze::detach_account(&mut self.data, &pending_uuid);
                    self.confirm_delete = None;
                    self.selected = Page::Dashboard;
                    self.dirty = true;
                } else {
                    self.confirm_delete = None;
                    self.file_error =
                        Some(String::from("Delete failed: account data is malformed."));
                }
            }
        }

        crate::nav::show_top_bar(self, ui);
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
                            Page::CashFlow => crate::cashflow::show(self, ui),
                            Page::Checks => crate::checks::show(self, ui),
                            Page::YearlyUpdate => crate::upkeep::show(self, ui),
                            Page::ImportActuals => crate::actuals::show(self, ui),
                            Page::Figures => crate::checks::show_figures(ui),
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
    fn actuals_go_into_the_plan_and_undo_takes_them_back() {
        use egui_kittest::kittest::Queryable;
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Opened {
            path: None,
            name: String::from("sample_plan.json"),
            text: sample_plan(),
        });
        harness.run();
        let before = harness.state().data.clone();
        let expense = "c9c9c9c9-c9c9-c9c9-c9c9-c9c9c9c9c9c9";
        let figure = |id: &str, year: u32, value: f64| {
            serde_json::json!({ "accountId": id, "accountName": "x", "year": year,
                                "value": value, "source": "Grocery" })
        };
        harness.state_mut().selected = Page::ImportActuals;
        harness.state().file_io.inject(FileEvent::ActualsOpened {
            name: String::from("fpapp-actuals.json"),
            text: serde_json::json!({
                "format": "fpapp-actuals", "version": 2, "generated": "2026-01-02",
                "figures": [
                    figure(expense, 2024, 41250.75),
                    figure("not-in-the-plan", 2024, 1.0),
                ],
                "cash": { "asOf": "2024-12-31", "value": 8200.5, "source": "Checking" }
            })
            .to_string(),
        });
        harness.run();
        // opening the file changes nothing
        assert_eq!(harness.state().data, before);
        assert_eq!(harness.state().suggested_file_name(), "sample_plan.json");
        harness.get_by_label("Left out: not in this plan");
        harness.get_by_label("Put 2 Figures into the Plan").click();
        harness.run();
        harness.step();
        harness.run();
        let app = harness.state();
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!(app.data["accounts"][expense]["table"]["2024"], 41250.75);
        assert_eq!(app.data["settings"]["cash"]["starting"], 8200.5);
        assert!(app.modified && app.can_undo());

        harness.state_mut().undo();
        harness.run();
        assert_eq!(harness.state().data, before);
    }

    #[test]
    fn the_sample_actuals_all_fit_the_sample_plan() {
        // in the layout the Ledger app writes, so this also checks the two agree
        // on the file's layout
        use egui_kittest::kittest::Queryable;
        let text = include_str!("../../examples/sample_actuals.json");
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::Opened {
            path: None,
            name: String::from("sample_plan.json"),
            text: sample_plan(),
        });
        harness.state().file_io.inject(FileEvent::ActualsOpened {
            name: String::from("sample_actuals.json"),
            text: text.to_string(),
        });
        harness.state_mut().selected = Page::ImportActuals;
        harness.run();
        harness.state_mut().selected = Page::ImportActuals;
        harness.run();
        assert_eq!(harness.state().file_error, None);
        harness.get_by_label("Put 6 Figures into the Plan").click();
        harness.run();
        assert!(
            harness.state().error.is_none(),
            "{:?}",
            harness.state().error
        );
        harness.get_by_label("Put 0 Figures into the Plan");
    }

    #[test]
    fn a_plan_opened_as_actuals_is_refused() {
        let mut harness = harness();
        harness.state().file_io.inject(FileEvent::ActualsOpened {
            name: String::from("sample_plan.json"),
            text: sample_plan(),
        });
        harness.run();
        let app = harness.state();
        assert!(app.actuals.is_none() && app.data.is_null());
        assert!(
            app.file_error
                .as_deref()
                .is_some_and(|e| e.contains("not an actuals file"))
        );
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
            app.file_error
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
        let mut pages = vec![
            Page::Settings,
            Page::Dashboard,
            Page::CashFlow,
            Page::Checks,
            Page::YearlyUpdate,
            Page::ImportActuals,
            Page::Figures,
        ];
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
            app.file_error
                .as_deref()
                .unwrap_or_default()
                .contains("notes.json"),
            "expected a file error, got {:?}",
            app.file_error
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
            harness.state().file_error.as_deref(),
            Some("Failed to save file: nope")
        );
    }
}
