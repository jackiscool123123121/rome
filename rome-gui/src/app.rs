use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc;

use eframe::egui;
use rome_core::disk::{DiskHeader, SongEntry};
use rome_core::proto::BatteryStatus;

use crate::bundle::BundleSource;
use crate::jobs::{self, AddMode, Job, JobMsg, SongInput};
use crate::theme;

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Songs,
    Bundle,
    Info,
    Device,
    Flash,
    Diagnostics,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::Songs => "Songs",
            Self::Bundle => "Bundles",
            Self::Info => "Overview",
            Self::Device => "Maintenance",
            Self::Flash => "Firmware",
            Self::Diagnostics => "Diagnostics",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Songs => "Manage the music on your SP-1 and queue new songs for transfer.",
            Self::Bundle => "Share a set of songs and their stems in a single file.",
            Self::Info => "Check the battery, storage and song catalog on your SP-1.",
            Self::Device => "Prepare the storage or switch your SP-1 into bootloader mode.",
            Self::Flash => "Install a firmware image through the SP-1 bootloader.",
            Self::Diagnostics => "Read audio and device health data for troubleshooting.",
        }
    }
}

/// First-run setup runs across a few frames rather than blocking main()
/// before the event loop starts (native dialogs are unreliable that early):
/// frame 1 shows "installing..." if this is a new user, frame 2 does the
/// actual copy, frame 3 (existing or new users alike) may show the
/// macOS-only "move to Applications?" dialog.
#[derive(PartialEq)]
enum FirstFrameStage {
    NotStarted,
    Installing,
    Offering,
    Done,
}

pub struct RomeApp {
    pub(crate) tab: Tab,
    tx: mpsc::Sender<JobMsg>,
    rx: mpsc::Receiver<JobMsg>,
    pub(crate) busy: bool,
    pub(crate) progress: f32,
    pub(crate) eta_secs: Option<f32>,
    activity: VecDeque<String>,
    show_activity: bool,
    status: String,
    status_error: bool,
    checking_connection: bool,
    initial_refresh: bool,
    pub(crate) header: Option<DiskHeader>,
    pub(crate) songs: Vec<SongEntry>,
    pub(crate) storage_total_bytes: Option<u64>,
    pub(crate) battery: Option<BatteryStatus>,
    pub(crate) diagnostics_text: String,

    // Add-song form (Songs tab)
    pub(crate) add_mode: AddMode,
    pub(crate) new_name: String,
    pub(crate) new_stems: [Option<PathBuf>; 4],
    pub(crate) new_combined: Option<PathBuf>,
    pub(crate) queue: Vec<(String, SongInput)>,

    // Bundle tab
    pub(crate) bundle_add_mode: AddMode,
    pub(crate) bundle_new_name: String,
    pub(crate) bundle_new_stems: [Option<PathBuf>; 4],
    pub(crate) bundle_new_combined: Option<PathBuf>,
    pub(crate) bundle_items: Vec<(String, BundleSource)>,

    // Flash form
    pub(crate) flash_port: String,
    pub(crate) flash_path: Option<PathBuf>,
    pub(crate) ports: Vec<String>,

    pub(crate) format_confirm: bool,

    first_frame: FirstFrameStage,
}

impl RomeApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            tab: Tab::Songs,
            tx,
            rx,
            busy: false,
            progress: 0.0,
            eta_secs: None,
            activity: VecDeque::new(),
            show_activity: false,
            status: "Ready".into(),
            status_error: false,
            checking_connection: false,
            initial_refresh: true,
            header: None,
            songs: Vec::new(),
            storage_total_bytes: None,
            battery: None,
            diagnostics_text: String::new(),
            add_mode: AddMode::FourStems,
            new_name: String::new(),
            new_stems: Default::default(),
            new_combined: None,
            queue: Vec::new(),
            bundle_add_mode: AddMode::FourStems,
            bundle_new_name: String::new(),
            bundle_new_stems: Default::default(),
            bundle_new_combined: None,
            bundle_items: Vec::new(),
            flash_port: String::new(),
            flash_path: None,
            ports: Vec::new(),
            format_confirm: false,
            first_frame: FirstFrameStage::NotStarted,
        };
        app.ports = rome_core::list_serial_ports().unwrap_or_default();
        app
    }

    pub(crate) fn spawn(&mut self, job: Job, ctx: &egui::Context) {
        self.busy = true;
        self.progress = 0.0;
        self.eta_secs = None;
        self.checking_connection = matches!(job, Job::Refresh);
        self.format_confirm = false;
        self.report(job.label(), false);
        jobs::run_job(job, self.tx.clone(), ctx.clone());
    }

    pub(crate) fn report(&mut self, message: impl Into<String>, error: bool) {
        self.status = message.into();
        self.status_error = error;
        const ACTIVITY_LIMIT: usize = 100;
        if self.activity.len() == ACTIVITY_LIMIT {
            self.activity.pop_front();
        }
        self.activity.push_back(self.status.clone());
    }

    pub(crate) fn library_ready(&self) -> bool {
        self.header.as_ref().is_some_and(DiskHeader::is_valid)
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                JobMsg::Info(snap) => {
                    self.header = Some(snap.header);
                    self.songs = snap.songs;
                    self.storage_total_bytes = snap.storage_total_bytes;
                    self.battery = snap.battery;
                    if self.checking_connection {
                        self.report("SP-1 refreshed", false);
                    }
                }
                JobMsg::Progress { frac, eta_secs } => {
                    self.progress = frac;
                    self.eta_secs = eta_secs;
                }
                JobMsg::Log(message) => self.report(message, false),
                JobMsg::Warning(message) => self.report(message, true),
                JobMsg::TransferFailed(mut items) => {
                    items.append(&mut self.queue);
                    self.queue = items;
                }
                JobMsg::BundleSaveFailed(mut items) => {
                    items.append(&mut self.bundle_items);
                    self.bundle_items = items;
                }
                JobMsg::Disconnected => {
                    self.header = None;
                    self.songs.clear();
                    self.storage_total_bytes = None;
                    self.battery = None;
                    self.format_confirm = false;
                }
                JobMsg::Diagnostics(text) => {
                    self.diagnostics_text = text;
                    self.report("Diagnostics ready", false);
                }
                JobMsg::Error(error) => {
                    // A user can still retry after the USB claim retry in open_dev fails.
                    #[cfg(target_os = "macos")]
                    if error.contains("PERMISSION DENIED") {
                        match rome_core::relaunch_elevated_macos() {
                            Ok(true) => std::process::exit(0),
                            Ok(false) => self.report("Administrator access was declined.", true),
                            Err(err) => {
                                self.report(format!("{error}\nCould not elevate: {err:#}"), true)
                            }
                        }
                        continue;
                    }
                    self.report(error, true);
                }
                JobMsg::Done => {
                    self.busy = false;
                    self.checking_connection = false;
                }
            }
        }
    }

    /// Advance first-run setup by one step per frame -- see FirstFrameStage.
    /// Spread across frames so the "installing..." text actually gets a
    /// chance to paint, and so the macOS move-to-Applications dialog (a
    /// blocking native call) only ever fires once the event loop is
    /// definitely pumping frames, not synchronously from main().
    fn drive_first_frame(&mut self, ctx: &egui::Context) {
        match self.first_frame {
            FirstFrameStage::NotStarted => {
                if crate::install::is_new_user() {
                    self.report("Installing the Rome CLI…", false);
                    self.first_frame = FirstFrameStage::Installing;
                } else {
                    self.first_frame = FirstFrameStage::Offering;
                }
                ctx.request_repaint();
            }
            FirstFrameStage::Installing => {
                if let Some(msg) = crate::install::install_cli_for_new_user() {
                    self.report(msg, false);
                } else if self.status == "Installing the Rome CLI…" {
                    self.status = "Ready".into();
                }
                self.first_frame = FirstFrameStage::Offering;
                ctx.request_repaint();
            }
            FirstFrameStage::Offering => {
                crate::install::maybe_offer_move_to_applications();
                self.first_frame = FirstFrameStage::Done;
            }
            FirstFrameStage::Done => {}
        }
    }
}

impl RomeApp {
    fn navigation(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("navigation")
            .exact_width(177.0)
            .resizable(false)
            .frame(theme::panel(theme::SIDEBAR, 16.0, 22.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 9.0, theme::ACCENT);
                    for (index, height) in [10.0, 19.0, 14.0, 8.0].into_iter().enumerate() {
                        let center = rect.center() + egui::vec2(index as f32 * 5.0 - 7.5, 0.0);
                        let bar = egui::Rect::from_center_size(center, egui::vec2(2.5, height));
                        ui.painter().rect_filled(bar, 1.25, theme::FIELD);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            egui::RichText::new("Rome")
                                .size(23.0)
                                .strong()
                                .color(theme::TEXT),
                        );
                        ui.weak("SP-1 companion");
                    });
                });

                for (group, tabs) in [
                    ("LIBRARY", &[Tab::Songs, Tab::Bundle][..]),
                    (
                        "DEVICE",
                        &[Tab::Info, Tab::Device, Tab::Flash, Tab::Diagnostics][..],
                    ),
                ] {
                    ui.add_space(23.0);
                    ui.label(
                        egui::RichText::new(group)
                            .small()
                            .strong()
                            .color(theme::MUTED),
                    );
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.visuals_mut().widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
                        ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::NONE;
                        for &tab in tabs {
                            let selected = self.tab == tab;
                            let button = egui::Button::new(
                                egui::RichText::new(tab.label()).color(if selected {
                                    theme::ACCENT
                                } else {
                                    theme::TEXT
                                }),
                            )
                            .selected(selected)
                            .rounding(7.0)
                            .min_size(egui::vec2(ui.available_width(), 36.0));
                            ui.with_layout(
                                egui::Layout::top_down_justified(egui::Align::Min),
                                |ui| {
                                    if ui.add(button).clicked() {
                                        self.tab = tab;
                                        self.format_confirm = false;
                                    }
                                },
                            );
                        }
                    });
                }
            });
    }

    fn connection_bar(&mut self, ctx: &egui::Context) {
        let (text, color) = if self.checking_connection {
            ("Checking connection…", theme::ACCENT)
        } else if self.library_ready() {
            ("SP-1 connected", theme::ACCENT)
        } else if self.header.is_some() {
            ("SP-1 connected · Needs setup", theme::WARNING)
        } else {
            ("SP-1 disconnected", theme::MUTED)
        };

        egui::TopBottomPanel::top("connection")
            .frame(theme::panel(theme::CANVAS, 23.0, 11.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.5, color);
                    ui.label(egui::RichText::new(text).color(color).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Refresh device"))
                            .clicked()
                        {
                            self.spawn(Job::Refresh, ctx);
                        }
                    });
                });
            });
    }

    fn activity_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status")
            .frame(theme::panel(theme::SIDEBAR, 16.0, 8.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Activity").clicked() {
                        self.show_activity = !self.show_activity;
                    }
                    if self.busy {
                        ui.spinner();
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(self.status.lines().next().unwrap_or_default())
                                .color(if self.status_error {
                                    theme::WARNING
                                } else {
                                    theme::MUTED
                                }),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&self.status);
                });
                if self.busy && self.progress > 0.0 {
                    let percent = format!("{:.0}%", self.progress * 100.0);
                    let text = match self.eta_secs {
                        Some(eta) => format!("{percent} · {} left", jobs::format_eta(eta)),
                        None => percent,
                    };
                    ui.add(theme::progress(self.progress, text));
                }
            });
    }

    fn activity_window(&mut self, ctx: &egui::Context) {
        if !self.show_activity {
            return;
        }
        egui::Window::new("Activity")
            .open(&mut self.show_activity)
            .default_width(440.0)
            .show(ctx, |ui| {
                if self.activity.is_empty() {
                    ui.weak("No recent activity.");
                    return;
                }
                let text = self
                    .activity
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if ui.button("Copy activity").clicked() {
                    ctx.copy_text(text.clone());
                }
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(text).monospace());
                    });
            });
    }
}

impl eframe::App for RomeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        self.drive_first_frame(ctx);
        if self.initial_refresh && self.first_frame == FirstFrameStage::Done {
            self.initial_refresh = false;
            if !self.busy {
                self.spawn(Job::Refresh, ctx);
            }
        }

        self.activity_bar(ctx);
        self.navigation(ctx);
        self.connection_bar(ctx);
        egui::CentralPanel::default()
            .frame(theme::panel(theme::CANVAS, 23.0, 8.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(self.tab.label())
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(self.tab.label())
                                .size(34.0)
                                .strong()
                                .color(theme::TEXT),
                        );
                        ui.weak(self.tab.description());
                        ui.add_space(9.0);
                        ui.spacing_mut().item_spacing.y = 13.0;
                        match self.tab {
                            Tab::Songs => self.songs_tab(ui, ctx),
                            Tab::Bundle => self.bundle_tab(ui, ctx),
                            Tab::Info => self.info_tab(ui),
                            Tab::Device => self.device_tab(ui, ctx),
                            Tab::Flash => self.flash_tab(ui, ctx),
                            Tab::Diagnostics => self.diagnostics_tab(ui, ctx),
                        }
                        ui.add_space(9.0);
                    });
            });
        self.activity_window(ctx);
    }
}
