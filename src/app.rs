use eframe::egui::{self, RichText, Stroke, Rounding};
use crate::state::*;
use crate::theme::{self, apply_theme, BG_DARK, BG_HEADER, BORDER, TEXT_MUTED, tab_button, wide_accent_button, status_label};
use crate::i18n::tr;
use crate::ffmpeg;
use crate::process::spawn_process;
use crate::tabs;
use crate::widgets::{progress::progress_bar, file_card::file_card};
use std::fs;
use std::path::PathBuf;

pub struct RustCutApp {
    pub state: AppState,
}

impl RustCutApp {
    fn handle_dropped(&mut self, paths: Vec<PathBuf>) {
        // Flatten folders (top level only).
        let mut files: Vec<PathBuf> = Vec::new();
        for p in paths {
            if p.is_dir() {
                if let Ok(entries) = fs::read_dir(&p) {
                    for entry in entries.filter_map(|e| e.ok()) {
                        let fp = entry.path();
                        if fp.is_file() {
                            files.push(fp);
                        }
                    }
                }
            } else if p.is_file() {
                files.push(p);
            }
        }

        // Partition: video inputs vs audio (replacement candidate) vs cover images.
        let mut new_videos: Vec<PathBuf> = Vec::new();
        let mut new_audios: Vec<PathBuf> = Vec::new();
        let mut dropped_images: Vec<PathBuf> = Vec::new();
        let mut dropped_subs: Vec<PathBuf> = Vec::new();
        for f in files {
            if self.state.input_paths.contains(&f) {
                continue;
            }
            if is_video_path(&f) && is_supported_media_path(&f) {
                new_videos.push(f);
            } else if is_audio_path(&f) && is_supported_media_path(&f) {
                new_audios.push(f);
            } else if is_image_path(&f) {
                dropped_images.push(f);
            } else if is_subtitle_path(&f) {
                dropped_subs.push(f);
            }
        }

        // Videos always become inputs (new files get focus, not index 0).
        let mut added = 0usize;
        let mut first_new: Option<usize> = None;
        for v in new_videos {
            if first_new.is_none() {
                first_new = Some(self.state.input_paths.len());
            }
            self.state.input_paths.push(v);
            added += 1;
        }
        if added > 0 {
            self.state.current_input_index = first_new.unwrap_or(0);
            ffmpeg::probe_input(&mut self.state);
            self.state.on_input_selected();
            let t = tr(self.state.lang);
            self.state.status_msg = format!("{} (+{})", t.file_added, added);
        }

        // Audio drop semantics: onto a video context it wires straight as the
        // replacement track; otherwise it joins the input list (cuttable).
        let video_context = !self.state.input_paths.is_empty()
            && (first_new.is_some() || self.state.has_video_stream);
        if !new_audios.is_empty() && video_context {
            let rep = new_audios.remove(0);
            let name = rep.file_name().unwrap_or_default().to_string_lossy().to_string();
            let dur = ffmpeg::probe_audio_duration(&self.state, &rep);
            self.state.replace_audio_path = Some(rep);
            self.state.replace_audio_duration_sec = dur;
            self.state.replace_audio_offset_sec = 0.0;
            let t = tr(self.state.lang);
            self.state.status_msg = format!("{}: {} ({:.0}s)", t.replace_added, name, dur);
            for rest in new_audios {
                self.state.input_paths.push(rest);
            }
            // Video stays selected (audio joined as replacement, not input).
        } else {
            let mut added_audio = 0usize;
            for a in new_audios {
                if first_new.is_none() {
                    first_new = Some(self.state.input_paths.len());
                }
                self.state.input_paths.push(a);
                added_audio += 1;
            }
            if added_audio > 0 {
                self.state.current_input_index = first_new.unwrap_or(0);
                ffmpeg::probe_input(&mut self.state);
                self.state.on_input_selected();
                let t = tr(self.state.lang);
                self.state.status_msg = format!("{} (+{})", t.file_added, added_audio);
            }
        }
        // Dropped cover art wires straight to MP3 → MP4 (mp3+jpg in one drop).
        if !dropped_images.is_empty()
            && !self.state.has_video_stream
            && self.state.has_audio_stream
            && !self.state.input_paths.is_empty()
        {
            let cover = dropped_images[0].clone();
            let name = cover.file_name().unwrap_or_default().to_string_lossy().to_string();
            self.state.cover_image_path = Some(cover);
            let t = tr(self.state.lang);
            self.state.status_msg = format!("{}: {}", t.cover_added, name);
        }
        // Dropped subtitles wire straight to the burner (video must be loaded).
        if !dropped_subs.is_empty()
            && !self.state.input_paths.is_empty()
            && self.state.has_video_stream
        {
            let sub = dropped_subs[0].clone();
            let name = sub.file_name().unwrap_or_default().to_string_lossy().to_string();
            let entries = crate::subtitles::parse_srt(&sub);
            let count = entries.len();
            self.state.subtitle_entries = entries;
            self.state.subtitle_loaded_path = Some(sub.clone());
            self.state.subtitle_path = Some(sub);
            self.state.subtitle_selected = None;
            // Sub file handy → burn-in-combine defaults ON.
            self.state.subtitle_burn_in_convert = true;
            let t = tr(self.state.lang);
            self.state.status_msg = format!("{}: {} ({} sor)", t.subtitle_loaded, name, count);
        }
    }
}

impl Default for RustCutApp {
    fn default() -> Self {
        Self {
            state: AppState::default(),
        }
    }
}

impl eframe::App for RustCutApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        apply_theme(ctx);
        let t = tr(self.state.lang);

        let mut start_cmd = false;

        // Drag & drop support (files, folders, multiple videos)
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect()
        });
        if !dropped.is_empty() && !self.state.process_progress.lock().unwrap().running {
            self.handle_dropped(dropped);
        }

        // Advance the video preview player
        self.state.player.update(ctx);

        // Update status from background process and manage queue
        {
            let mut p = self.state.process_progress.lock().unwrap();
            if p.finished {
                if p.success {
                    self.state.current_input_index += 1;
                    if self.state.current_input_index < self.state.input_paths.len() {
                        // Start the next file
                        start_cmd = true;
                        p.finished = false; 
                    } else {
                        self.state.status_msg = t.process_finished.to_string();
                        p.finished = false;
                        self.state.current_input_index = 0; // reset for next batch
                    }
                } else {
                    self.state.status_msg = format!("{} {}", t.process_failed, p.error_msg);
                    p.finished = false;
                }
            }
        }

        if start_cmd {
            ffmpeg::probe_input(&mut self.state);
        }

        // Header Panel
        egui::TopBottomPanel::top("header_panel")
            .frame(egui::Frame::none().fill(BG_HEADER).inner_margin(12.0).stroke(Stroke::new(1.0_f32, BORDER)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.heading(RichText::new(t.app_title).size(22.0).strong().color(theme::ACCENT));
                        ui.label(RichText::new(t.app_subtitle).size(12.0).color(TEXT_MUTED));
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn = ui.button(RichText::new(if self.state.lang == Language::Hungarian { "HU" } else { "EN" }).strong());
                        if btn.clicked() {
                            self.state.lang = if self.state.lang == Language::Hungarian { Language::English } else { Language::Hungarian };
                            self.state.save_language();
                            if self.state.status_msg.starts_with("\u{26a1}") {
                                self.state.status_msg = if self.state.lang == Language::English {
                                    "\u{26a1} System ready".to_string()
                                } else {
                                    "\u{26a1} Rendszer k\u{00e9}sz".to_string()
                                };
                            }
                        }
                    });
                });
            });

        // Bottom Panel (MUST be defined before CentralPanel to correctly reserve space)
        egui::TopBottomPanel::bottom("bottom_panel")
            .frame(egui::Frame::none().fill(BG_HEADER).inner_margin(12.0).stroke(Stroke::new(1.0_f32, BORDER)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.state.show_preview, t.show_preview);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(t.copy_preview).clicked() {
                            let txt = ffmpeg::get_preview_text(&self.state);
                            ui.ctx().output_mut(|o| o.copied_text = txt);
                            self.state.status_msg = t.copied_msg.to_string();
                        }
                    });
                });

                if self.state.show_preview {
                    egui::Frame::none().fill(BG_DARK).rounding(Rounding::same(4.0)).inner_margin(8.0).show(ui, |ui| {
                        ui.add_sized([ui.available_width(), 40.0], egui::Label::new(
                            RichText::new(ffmpeg::get_preview_text(&self.state)).monospace().size(11.0).color(TEXT_MUTED)
                        ));
                    });
                }

                ui.add_space(8.0);

                let is_running = self.state.process_progress.lock().unwrap().running;

                if is_running {
                    {
                        let p = self.state.process_progress.lock().unwrap();
                        progress_bar(ui, &p, self.state.lang);
                    }

                    if self.state.input_paths.len() > 1 {
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("{}: {} / {} ...", t.batch_progress_fmt, self.state.current_input_index + 1, self.state.input_paths.len())).color(TEXT_MUTED).size(11.0));
                    }

                    ui.add_space(6.0);
                    if ui.button(t.cancel_process).clicked() {
                        if let Ok(mut p) = self.state.process_progress.lock() {
                            p.cancel_requested = true;
                        }
                        self.state.status_msg = t.cancel_process.to_string();
                    }

                    ctx.request_repaint(); // Keep UI updating while running
                } else {
                    ui.horizontal(|ui| {
                        status_label(ui, &self.state.status_msg);
                    });

                    ui.add_space(8.0);

                    // Start Process Button
                    if wide_accent_button(ui, t.start_process, !is_running && !self.state.input_paths.is_empty()).clicked() {
                        self.state.current_input_index = 0;
                        ffmpeg::probe_input(&mut self.state);
                        start_cmd = true;
                    }
                }
            });

        // Main Central Panel — a SINGLE outer vertical scroll wraps everything
        // (file list + tabs + content). The old nested horizontal tab-scroll
        // swallowed vertical wheel events, so the page felt stuck while the
        // top button row just jittered.
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| {
                // Leave gap between content and scrollbar
                ui.set_max_width((ui.available_width() - 20.0).max(0.0));
                if self.state.current_tab != AppTab::Settings {
                    file_card(ui, &mut self.state);
                }

                ui.add_space(16.0);

                // Tab Navigation (wraps to 2 rows on narrow windows — no nested
                // scroll area, so the mouse wheel always reaches the page scroll)
                ui.horizontal_wrapped(|ui| {
                    if tab_button(ui, t.tab_convert, self.state.current_tab == AppTab::Convert).clicked() { self.state.current_tab = AppTab::Convert; }
                    if tab_button(ui, t.tab_split, self.state.current_tab == AppTab::Split).clicked() { self.state.current_tab = AppTab::Split; }
                    if tab_button(ui, t.tab_extract, self.state.current_tab == AppTab::ExtractAudio).clicked() { self.state.current_tab = AppTab::ExtractAudio; }
                    if tab_button(ui, t.tab_cut, self.state.current_tab == AppTab::Cut).clicked() { self.state.current_tab = AppTab::Cut; }
                    if tab_button(ui, t.tab_audio_cut, self.state.current_tab == AppTab::AudioCut).clicked() { self.state.current_tab = AppTab::AudioCut; }
                    if tab_button(ui, t.tab_tools, self.state.current_tab == AppTab::Tools).clicked() { self.state.current_tab = AppTab::Tools; }
                    if tab_button(ui, t.tab_settings, self.state.current_tab == AppTab::Settings).clicked() { self.state.current_tab = AppTab::Settings; }
                });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);

                // Tab Content
                match self.state.current_tab {
                    AppTab::Convert => tabs::convert::render(ui, &mut self.state),
                    AppTab::Split => tabs::split::render(ui, &mut self.state),
                    AppTab::ExtractAudio => tabs::extract::render(ui, &mut self.state),
                    AppTab::Cut => tabs::cut::render(ui, &mut self.state),
                    AppTab::AudioCut => tabs::audio_cut::render(ui, &mut self.state),
                    AppTab::Tools => tabs::tools::render(ui, &mut self.state),
                    AppTab::Settings => tabs::settings::render(ui, &mut self.state),
                }
            });
        });

        if start_cmd {
            let mut work_duration = self.state.input_duration_sec;
            let cmd = match self.state.current_tab {
                AppTab::Convert => ffmpeg::cmd_convert(&self.state),
                AppTab::Split => ffmpeg::cmd_split(&self.state),
                AppTab::ExtractAudio => ffmpeg::cmd_extract_audio(&self.state),
                AppTab::Cut => {
                    // Multi-range delete: progress over the kept total.
                    work_duration = ffmpeg::cut_keep_parts(&self.state)
                        .iter()
                        .map(|(s, e)| e - s)
                        .sum::<f64>()
                        .max(0.0);
                    ffmpeg::cmd_cut(&self.state)
                }
                AppTab::AudioCut => {
                    work_duration = (self.state.audio_cut_out_sec - self.state.audio_cut_in_sec).max(0.0);
                    ffmpeg::cmd_audio_cut(&self.state)
                }
                AppTab::Tools => match self.state.active_tool {
                    ActiveTool::Fixer => ffmpeg::cmd_remux(&self.state),
                    ActiveTool::Subtitle => ffmpeg::cmd_burn_subtitles(&self.state),
                },
                _ => None,
            };

            if let Some(c) = cmd {
                spawn_process(c, self.state.process_progress.clone(), work_duration);
            } else {
                self.state.status_msg = t.incomplete.to_string();
            }
        }
    }
}
