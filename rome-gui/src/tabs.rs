use std::path::PathBuf;

use eframe::egui::{self, Align, Button, Label, Layout, RichText, Ui};
use rome_core::disk::SongEntry;

use crate::app::{RomeApp, Tab};
use crate::bundle::{self, BundleSource};
use crate::jobs::{AddMode, Job, SongInput};
use crate::theme;

fn file_picker(ui: &mut Ui, label: &str, file: &mut Option<PathBuf>, extensions: &[&str]) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(66.0, ui.spacing().interact_size.y),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(label);
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .button(if file.is_some() {
                    "Change…"
                } else {
                    "Choose…"
                })
                .on_hover_text(format!("Choose {label}"))
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(label, extensions)
                    .pick_file()
                {
                    *file = Some(path);
                }
            }

            let name = file
                .as_deref()
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy());
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let text = match name.as_deref() {
                    Some(name) => RichText::new(name),
                    None => RichText::new("No file selected").color(theme::MUTED),
                };
                let response = ui.add(Label::new(text).truncate());
                if let Some(path) = file.as_deref() {
                    response.on_hover_text(path.display().to_string());
                }
            });
        });
    });
}

fn song_form(
    ui: &mut Ui,
    id: &str,
    name: &mut String,
    mode: &mut AddMode,
    stems: &mut [Option<PathBuf>; 4],
    combined: &mut Option<PathBuf>,
    action: &str,
) -> Option<(String, SongInput)> {
    ui.label("Song name");
    ui.add(
        egui::TextEdit::singleline(name)
            .desired_width(f32::INFINITY)
            .hint_text("Enter a song name"),
    );
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(mode, AddMode::FourStems, "Four stem files");
        ui.selectable_value(mode, AddMode::CombinedWav, "Combined WAV");
    });

    let files_ready = match mode {
        AddMode::FourStems => {
            for (i, file) in stems.iter_mut().enumerate() {
                ui.push_id((id, i), |ui| {
                    file_picker(
                        ui,
                        &format!("Stem {}", i + 1),
                        file,
                        &["wav", "flac", "mp3", "ogg"],
                    );
                });
            }
            stems.iter().all(Option::is_some)
        }
        AddMode::CombinedWav => {
            ui.push_id((id, "combined"), |ui| {
                file_picker(ui, "WAV file", combined, &["wav"])
            });
            ui.weak(
                "Channels 1–2, 3–4, 5–6 and 7–8 become stems 1–4. Missing channels are silent.",
            );
            combined.is_some()
        }
    };

    let ready = files_ready && !name.trim().is_empty();
    if !ui
        .add_enabled(ready, theme::primary(action))
        .on_disabled_hover_text("Enter a song name and choose the audio files.")
        .clicked()
    {
        return None;
    }

    let input = match mode {
        AddMode::FourStems => {
            SongInput::FourStems(std::array::from_fn(|i| stems[i].take().unwrap()))
        }
        AddMode::CombinedWav => SongInput::CombinedWav(combined.take().unwrap()),
    };
    *stems = Default::default();
    *combined = None;
    Some((std::mem::take(name), input))
}

fn track_row(ui: &mut Ui, name: &str, detail: &str, actions: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            actions(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(Label::new(RichText::new(name).strong()).truncate())
                        .on_hover_text(name);
                    if !detail.is_empty() {
                        ui.label(RichText::new(detail).small().color(theme::MUTED));
                    }
                });
            });
        });
    });
}

fn scroll_list(id: &str, height: f32) -> egui::ScrollArea {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(height)
        .auto_shrink([false, true])
}

fn duration(blocks: u64) -> String {
    let seconds = (blocks * 128 + 24000) / 48000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl RomeApp {
    pub(crate) fn songs_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        self.library_card(ui, ctx);
        if ui.available_width() >= 670.0 {
            ui.columns(2, |columns| {
                self.add_song_card(&mut columns[0]);
                self.queue_card(&mut columns[1], ctx);
            });
        } else {
            self.add_song_card(ui);
            self.queue_card(ui, ctx);
        }
    }

    fn library_card(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        theme::card(ui, |ui| {
            match &self.header {
                None => {
                    theme::section(ui, "On your SP-1");
                    ui.weak(
                        "Connect your SP-1 by USB, then select Refresh device to see its songs.",
                    );
                    return;
                }
                Some(header) if !header.is_valid() => {
                    theme::section(ui, "On your SP-1");
                    ui.colored_label(
                        theme::WARNING,
                        "Storage needs to be formatted before you can transfer songs.",
                    );
                    if ui.button("Open Maintenance").clicked() {
                        self.tab = Tab::Device;
                    }
                    return;
                }
                Some(_) => {}
            }

            let live: Vec<(u16, &SongEntry)> = self
                .songs
                .iter()
                .enumerate()
                .filter(|(_, entry)| !entry.is_free())
                .map(|(i, entry)| (i as u16, entry))
                .collect();
            theme::section(ui, &format!("On your SP-1 ({})", live.len()));
            if live.is_empty() {
                ui.weak("Your library is empty. Queue a song below to get started.");
                return;
            }

            let mut job = None;
            scroll_list("library_rows", 210.0).show(ui, |ui| {
                for (row, &(idx, entry)) in live.iter().enumerate() {
                    ui.push_id(idx, |ui| {
                        track_row(
                            ui,
                            entry.name_str(),
                            &duration(u64::from(entry.block_count)),
                            |ui| {
                                if ui.add_enabled(!self.busy, Button::new("Remove…")).clicked() {
                                    let result = rfd::MessageDialog::new()
                                        .set_title("Remove song from SP-1?")
                                        .set_description(format!(
                                            "Remove “{}” from the device library?",
                                            entry.name_str()
                                        ))
                                        .set_buttons(rfd::MessageButtons::YesNo)
                                        .set_level(rfd::MessageLevel::Warning)
                                        .show();
                                    if result == rfd::MessageDialogResult::Yes {
                                        job = Some(Job::RemoveSong { idx });
                                    }
                                }
                                if ui
                                    .add_enabled(
                                        !self.busy && row + 1 < live.len(),
                                        Button::new("Down"),
                                    )
                                    .clicked()
                                {
                                    job = Some(Job::SwapSongs {
                                        idx_a: idx,
                                        idx_b: live[row + 1].0,
                                    });
                                }
                                if ui
                                    .add_enabled(!self.busy && row > 0, Button::new("Up"))
                                    .clicked()
                                {
                                    job = Some(Job::SwapSongs {
                                        idx_a: idx,
                                        idx_b: live[row - 1].0,
                                    });
                                }
                            },
                        );
                    });
                }
            });
            if let Some(job) = job {
                self.spawn(job, ctx);
            }
        });
    }

    fn add_song_card(&mut self, ui: &mut Ui) {
        theme::card(ui, |ui| {
            theme::section(ui, "Add a song");
            if let Some(song) = song_form(
                ui,
                "song",
                &mut self.new_name,
                &mut self.add_mode,
                &mut self.new_stems,
                &mut self.new_combined,
                "Add to queue",
            ) {
                self.queue.push(song);
            }
        });
    }

    fn queue_card(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        theme::card(ui, |ui| {
            theme::section(ui, &format!("Transfer queue ({})", self.queue.len()));
            if self.queue.is_empty() {
                ui.weak("Add a song or import a bundle to fill the queue.");
                if ui.button("Open Bundles").clicked() {
                    self.tab = Tab::Bundle;
                }
                return;
            }

            let mut remove = None;
            scroll_list("queue_rows", 175.0).show(ui, |ui| {
                for (i, (name, input)) in self.queue.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        track_row(ui, name, input.mode_label(), |ui| {
                            if ui.add_enabled(!self.busy, Button::new("Remove")).clicked() {
                                remove = Some(i);
                            }
                        });
                    });
                }
            });
            if let Some(i) = remove {
                self.queue.remove(i);
                if self.queue.is_empty() {
                    return;
                }
            }

            let ready = self.library_ready();
            if !ready {
                if self.header.is_some() {
                    ui.weak("Format the device in Maintenance to transfer songs.");
                } else {
                    ui.weak("Connect your SP-1 and select Refresh device to transfer songs.");
                }
            }
            let label = if self.queue.len() == 1 {
                "Transfer song".into()
            } else {
                format!("Transfer {} songs", self.queue.len())
            };
            if ui
                .add_enabled(ready && !self.busy, theme::primary(label))
                .clicked()
            {
                let items = std::mem::take(&mut self.queue);
                self.spawn(Job::TransferQueue { items }, ctx);
            }
        });
    }

    pub(crate) fn bundle_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(!self.busy, Button::new("Import bundle…"))
                    .clicked()
                {
                    self.import_bundle();
                }
                if ui
                    .add_enabled(
                        !self.busy && !self.bundle_items.is_empty(),
                        theme::primary("Save bundle…"),
                    )
                    .on_disabled_hover_text("Add songs to the bundle before saving.")
                    .clicked()
                {
                    if let Some(dest) = rfd::FileDialog::new()
                        .set_file_name("bundle.rsp1")
                        .add_filter("SP-1 song bundle", &["rsp1", "zip"])
                        .save_file()
                    {
                        let items = std::mem::take(&mut self.bundle_items);
                        self.spawn(Job::SaveBundle { items, dest }, ctx);
                    }
                }
            });
            ui.weak("Import an .rsp1 or .zip bundle to add its songs to the transfer queue.");
        });
        if ui.available_width() >= 670.0 {
            ui.columns(2, |columns| {
                self.bundle_form_card(&mut columns[0]);
                self.bundle_contents_card(&mut columns[1]);
                self.bundle_device_card(&mut columns[1]);
            });
        } else {
            self.bundle_form_card(ui);
            self.bundle_contents_card(ui);
            self.bundle_device_card(ui);
        }
    }

    fn import_bundle(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("SP-1 song bundle", &["rsp1", "zip"])
            .pick_file()
        else {
            return;
        };
        match bundle::load_bundle(&path) {
            Ok(songs) => {
                let n = songs.len();
                self.queue.extend(
                    songs
                        .into_iter()
                        .map(|(name, stems)| (name, SongInput::FourStems(stems))),
                );
                self.report(
                    format!("Added {n} songs from the bundle to the transfer queue"),
                    false,
                );
                self.tab = Tab::Songs;
            }
            Err(e) => self.report(format!("Could not import bundle: {e:#}"), true),
        }
    }

    fn bundle_form_card(&mut self, ui: &mut Ui) {
        theme::card(ui, |ui| {
            theme::section(ui, "Add from files");
            if let Some((name, input)) = song_form(
                ui,
                "bundle_song",
                &mut self.bundle_new_name,
                &mut self.bundle_add_mode,
                &mut self.bundle_new_stems,
                &mut self.bundle_new_combined,
                "Add to bundle",
            ) {
                self.bundle_items.push((name, BundleSource::Local(input)));
            }
        });
    }

    fn bundle_device_card(&mut self, ui: &mut Ui) {
        theme::card(ui, |ui| {
            theme::section(ui, "Add from your SP-1");
            if !self.library_ready() {
                ui.weak("Connect a formatted SP-1 and refresh to see its songs.");
                return;
            }
            let mut live = self
                .songs
                .iter()
                .enumerate()
                .filter(|(_, entry)| !entry.is_free())
                .peekable();
            if live.peek().is_none() {
                ui.weak("There are no songs on your SP-1 yet.");
                return;
            }
            ui.weak("Keep your SP-1 connected while Rome saves songs from the device.");
            scroll_list("bundle_device_rows", 160.0).show(ui, |ui| {
                for (i, entry) in live {
                    ui.push_id(i, |ui| {
                        track_row(ui, entry.name_str(), "", |ui| {
                            if ui.button("Add").clicked() {
                                self.bundle_items.push((
                                    entry.name_str().to_string(),
                                    BundleSource::Device {
                                        block_start: entry.block_start,
                                        block_count: entry.block_count,
                                    },
                                ));
                            }
                        });
                    });
                }
            });
        });
    }

    fn bundle_contents_card(&mut self, ui: &mut Ui) {
        theme::card(ui, |ui| {
            theme::section(
                ui,
                &format!("Bundle contents ({})", self.bundle_items.len()),
            );
            if self.bundle_items.is_empty() {
                ui.weak("Add songs from files or from your SP-1 to build a bundle.");
                return;
            }

            let mut swap = None;
            let mut remove = None;
            scroll_list("bundle_rows", 230.0).show(ui, |ui| {
                for (i, (name, source)) in self.bundle_items.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        track_row(ui, name, source.label(), |ui| {
                            if ui.button("Remove").clicked() {
                                remove = Some(i);
                            }
                            if ui
                                .add_enabled(i + 1 < self.bundle_items.len(), Button::new("Down"))
                                .clicked()
                            {
                                swap = Some((i, i + 1));
                            }
                            if ui.add_enabled(i > 0, Button::new("Up")).clicked() {
                                swap = Some((i, i - 1));
                            }
                        });
                    });
                }
            });
            if let Some((a, b)) = swap {
                self.bundle_items.swap(a, b);
            }
            if let Some(i) = remove {
                self.bundle_items.remove(i);
            }
        });
    }

    pub(crate) fn device_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if self.header.is_none() {
            ui.weak("Connect your SP-1 by USB, then select Refresh device.");
        }
        theme::card(ui, |ui| {
            theme::section(ui, "Bootloader");
            ui.weak("Power off the SP-1, then press its Function button to wake it into the bootloader.");
            if ui
                .add_enabled(!self.busy, Button::new("Enter bootloader"))
                .clicked()
            {
                self.spawn(Job::Bootloader, ctx);
            }
            if ui.button("Open Firmware").clicked() {
                self.tab = Tab::Flash;
            }
        });
        theme::card(ui, |ui| {
            theme::section(ui, "Format storage");
            ui.colored_label(
                theme::DANGER,
                "Formatting permanently erases all songs on the device.",
            );
            ui.add_enabled(
                !self.busy,
                egui::Checkbox::new(
                    &mut self.format_confirm,
                    "I understand this erases all songs",
                ),
            );
            let ready = self.format_confirm && !self.busy;
            if ui
                .add_enabled(ready, theme::danger("Format storage"))
                .clicked()
            {
                self.format_confirm = false;
                self.spawn(Job::Format, ctx);
            }
        });
    }

    pub(crate) fn flash_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        theme::card(ui, |ui| {
            theme::section(ui, "Firmware setup");
            ui.weak("Put your SP-1 in bootloader mode before selecting a serial port.");
            if ui.button("Open Maintenance").clicked() {
                self.tab = Tab::Device;
            }
            ui.separator();
            ui.label("Serial port");
            ui.horizontal_wrapped(|ui| {
                let selected = if self.flash_port.is_empty() {
                    "Select a port"
                } else {
                    &self.flash_port
                };
                egui::ComboBox::from_id_salt("flash_port")
                    .selected_text(selected)
                    .width(215.0)
                    .truncate()
                    .show_ui(ui, |ui| {
                        if self.ports.is_empty() {
                            ui.weak("No serial ports found");
                        }
                        for port in &self.ports {
                            ui.selectable_value(&mut self.flash_port, port.clone(), port);
                        }
                    });
                if ui
                    .add_enabled(!self.busy, Button::new("Scan ports"))
                    .clicked()
                {
                    match rome_core::list_serial_ports() {
                        Ok(ports) => {
                            if !ports.contains(&self.flash_port) {
                                self.flash_port.clear();
                            }
                            self.ports = ports;
                        }
                        Err(e) => self.report(format!("Could not scan serial ports: {e:#}"), true),
                    }
                }
            });
            file_picker(ui, "Image", &mut self.flash_path, &["bin"]);
            let ready = !self.flash_port.is_empty() && self.flash_path.is_some() && !self.busy;
            if ui
                .add_enabled(ready, theme::primary("Flash firmware"))
                .on_disabled_hover_text("Select a serial port and a .bin firmware image.")
                .clicked()
            {
                self.spawn(
                    Job::Flash {
                        port: self.flash_port.clone(),
                        firmware: self.flash_path.clone().unwrap(),
                    },
                    ctx,
                );
            }
        });
    }

    pub(crate) fn info_tab(&mut self, ui: &mut Ui) {
        let Some(header) = &self.header else {
            theme::card(ui, |ui| {
                theme::section(ui, "No device connected");
                ui.weak("Connect your SP-1 by USB, then select Refresh device to load its status.");
            });
            return;
        };

        theme::card(ui, |ui| {
            theme::section(ui, "Song catalog");
            if header.is_valid() {
                let (count, blocks) = self
                    .songs
                    .iter()
                    .filter(|entry| !entry.is_free())
                    .fold((0, 0), |(count, blocks), entry| {
                        (count + 1, blocks + u64::from(entry.block_count))
                    });
                let unit = if count == 1 { "song" } else { "songs" };
                ui.label(format!("{count} {unit} · {} total", duration(blocks)));
                ui.weak(format!("Disk format v{}", header.version));
            } else {
                ui.colored_label(theme::WARNING, "Storage needs to be formatted.");
            }
        });
        theme::card(ui, |ui| {
            theme::section(ui, "Storage");
            let used = u64::from(header.next_free_block) * 512;
            match self.storage_total_bytes {
                Some(total) if total > 0 && header.is_valid() => {
                    let frac = (used as f32 / total as f32).clamp(0.0, 1.0);
                    ui.add(theme::progress(
                        frac,
                        format!(
                            "{:.1} GB of {:.1} GB",
                            used as f64 / 1e9,
                            total as f64 / 1e9
                        ),
                    ));
                }
                Some(total) if total > 0 => {
                    ui.label(format!("{:.1} GB capacity", total as f64 / 1e9));
                }
                _ if header.is_valid() => {
                    ui.label(format!(
                        "{:.1} GB used · Total capacity unavailable",
                        used as f64 / 1e9
                    ));
                }
                _ => {
                    ui.weak("Capacity unavailable.");
                }
            }
        });
        theme::card(ui, |ui| {
            theme::section(ui, "Battery");
            if let Some(battery) = &self.battery {
                if let Some(percent) = battery.percent {
                    ui.add(theme::progress(
                        percent as f32 / 100.0,
                        format!("About {percent}%"),
                    ));
                }
                let status = if battery.usb_present && battery.charging {
                    "Charging"
                } else if battery.usb_present {
                    "USB connected, battery idle"
                } else {
                    "On battery"
                };
                ui.label(status);
            } else {
                ui.weak("Battery status requires marisko v0.5.0 or newer.");
            }
        });
    }

    pub(crate) fn diagnostics_tab(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(!self.busy, theme::primary("Read diagnostics"))
                    .clicked()
                {
                    self.spawn(Job::Diagnostics, ctx);
                }
                if ui
                    .add_enabled(
                        !self.diagnostics_text.is_empty(),
                        Button::new("Copy report"),
                    )
                    .clicked()
                {
                    ctx.copy_text(self.diagnostics_text.clone());
                }
            });
            if self.diagnostics_text.is_empty() {
                ui.weak(if self.header.is_some() {
                    "Read diagnostics to see a report from your SP-1."
                } else {
                    "Connect your SP-1 by USB to read diagnostics."
                });
            } else {
                ui.separator();
                ui.label(RichText::new(&self.diagnostics_text).monospace());
            }
        });
    }
}
