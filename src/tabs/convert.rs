use eframe::egui::{self, RichText};
use crate::state::*;
use crate::theme::{styled_group, section_header, TEXT_MUTED, WARNING, SUCCESS};
use crate::i18n::tr;
use crate::widgets::preset_button::{preset_button, preset_card};
use crate::widgets::audio_track::{audio_track, AudioTrackCtx};
use rfd::FileDialog;

fn setting_row(ui: &mut egui::Ui, label: &str, add_combo: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        // Fixed label width -> combos always align (fixes the ragged Video Settings box)
        ui.add_sized(
            [150.0, 28.0],
            egui::Label::new(RichText::new(label).color(TEXT_MUTED)),
        );
        ui.add_space(8.0);
        add_combo(ui);
    });
    ui.add_space(2.0);
}

pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    let t = tr(state.lang);

    styled_group(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button(t.select_files_btn).clicked() {
                if let Some(files) = FileDialog::new().pick_files() {
                    for f in files {
                        if crate::state::is_supported_media_path(&f) && !state.input_paths.contains(&f) {
                            state.input_paths.push(f);
                        }
                    }
                    if !state.input_paths.is_empty() && !state.probe_success {
                        crate::ffmpeg::probe_input(state);
                        state.on_input_selected();
                    }
                }
            }
            if ui.button(t.select_folder_btn).clicked() {
                if let Some(folder) = FileDialog::new().pick_folder() {
                    if let Ok(entries) = std::fs::read_dir(folder) {
                        for entry in entries.filter_map(|e| e.ok()) {
                            let p = entry.path();
                            if p.is_file() && crate::state::is_supported_media_path(&p) && !state.input_paths.contains(&p) {
                                state.input_paths.push(p);
                            }
                        }
                        if !state.input_paths.is_empty() && !state.probe_success {
                            crate::ffmpeg::probe_input(state);
                        }
                    }
                }
            }
        });
    });

    ui.add_space(8.0);

    // Audio-only input (mp3…): no video track, so plain MP4 conversion is
    // refused. Offer Audio Cut jump + optional cover image → MP4 slideshow.
    if state.probe_success && !state.has_video_stream && state.has_audio_stream {
        styled_group(ui, |ui| {
            section_header(ui, t.audio_only_title);
            ui.label(RichText::new(t.audio_only_desc).size(12.0).color(TEXT_MUTED));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(t.goto_audio_cut).clicked() {
                    state.current_tab = AppTab::AudioCut;
                }
                if ui.button(t.pick_cover).clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Image", &["jpg", "jpeg", "png", "webp", "bmp"])
                        .pick_file()
                    {
                        state.cover_image_path = Some(path);
                    }
                }
                if state.cover_image_path.is_some() && ui.button("X").clicked() {
                    state.cover_image_path = None;
                }
            });
            if let Some(p) = &state.cover_image_path {
                ui.label(RichText::new(format!("🖼 {} -> MP4 slideshow", p.file_name().unwrap_or_default().to_string_lossy())).color(SUCCESS).size(11.0));
            }
        });
        ui.add_space(8.0);
    }

    // Presets
    ui.horizontal_wrapped(|ui| {
        if preset_button(ui, state.lang).clicked() {
            state.codec = Codec::H264;
            state.audio_mode = AudioMode::ReEncode;
            state.audio_bitrate_kbps = 192;
            state.framerate = Framerate::Source;
            state.audio_channels = AudioChannels::Stereo;
            state.quality_mode = QualityMode::MatchInput;
            state.container = "mp4".to_string();

            let mut need_downscale = false;
            let parts: Vec<&str> = state.input_resolution.split('×').collect();
            if parts.len() == 2 {
                if let (Ok(w), Ok(h)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                    if w > 1920 || h > 1080 {
                        need_downscale = true;
                    }
                }
            }

            state.resolution = if need_downscale { Resolution::FHD1080 } else { Resolution::Source };
            state.status_msg = t.preset_applied.to_string();
        }

        if preset_card(ui, t.modern_web_preset, t.modern_web_desc, "🌐", crate::theme::ACCENT).clicked() {
            state.codec = Codec::VP9;
            state.audio_mode = AudioMode::Opus;
            state.audio_bitrate_kbps = 128;
            state.quality_mode = QualityMode::MatchInput;
            state.container = "webm".to_string();
            state.status_msg = t.preset_applied.to_string();
        }
    });
    ui.add_space(8.0);

    styled_group(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.button(t.set_output_folder).clicked() {
                if let Some(path) = rfd::FileDialog::new().pick_folder() {
                    state.output_path_convert = Some(path);
                }
            }
            if let Some(p) = &state.output_path_convert {
                ui.label(p.to_string_lossy());
            } else {
                ui.label(RichText::new(t.auto_folder).color(crate::theme::TEXT_MUTED));
            }
        });
    });

    styled_group(ui, |ui| {
        section_header(ui, t.hardware_codec);
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut state.hw_mode, HardwareMode::Cpu, "CPU");
            ui.radio_value(&mut state.hw_mode, HardwareMode::NvidiaGpu, "NVIDIA");
            ui.radio_value(&mut state.hw_mode, HardwareMode::AmdGpu, "AMD");
        });
        if crate::ffmpeg::is_gpu_active(state) {
            let mut gpu_msg = format!("✅ {}: {}", t.gpu_active_label, crate::ffmpeg::encoder_name(state));
            // NVDEC decode offload is on when the input codec allows it.
            if crate::ffmpeg::use_cuda_decode(state) {
                gpu_msg.push_str(" + NVDEC");
            }
            ui.label(RichText::new(gpu_msg).color(SUCCESS).size(11.0));
        } else if state.hw_mode != HardwareMode::Cpu {
            ui.label(RichText::new(t.gpu_vp9_warn).color(WARNING).size(11.0));
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut state.codec, Codec::H264, "H.264");
            ui.radio_value(&mut state.codec, Codec::H265, "H.265");
            ui.radio_value(&mut state.codec, Codec::VP9, "VP9");
        });
        ui.horizontal(|ui| {
            ui.radio_value(&mut state.container, "mp4".to_string(), "MP4");
            ui.radio_value(&mut state.container, "webm".to_string(), "WebM");
        });
    });

    // ── Video settings: fixed-width rows so combos align ──
    styled_group(ui, |ui| {
        section_header(ui, t.video_settings);

        setting_row(ui, t.resolution_label, |ui| {
            egui::ComboBox::from_id_salt("res_combo")
                .width(200.0)
                .selected_text(state.resolution.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.resolution, Resolution::Source, Resolution::Source.label());
                    ui.selectable_value(&mut state.resolution, Resolution::UHD4K, Resolution::UHD4K.label());
                    ui.selectable_value(&mut state.resolution, Resolution::FHD1080, Resolution::FHD1080.label());
                    ui.selectable_value(&mut state.resolution, Resolution::HD720, Resolution::HD720.label());
                    ui.selectable_value(&mut state.resolution, Resolution::SD480, Resolution::SD480.label());
                });
        });

        setting_row(ui, t.framerate_label, |ui| {
            egui::ComboBox::from_id_salt("fps_combo")
                .width(200.0)
                .selected_text(state.framerate.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.framerate, Framerate::Source, Framerate::Source.label());
                    ui.selectable_value(&mut state.framerate, Framerate::Fps60, Framerate::Fps60.label());
                    ui.selectable_value(&mut state.framerate, Framerate::Fps50, Framerate::Fps50.label());
                    ui.selectable_value(&mut state.framerate, Framerate::Fps30, Framerate::Fps30.label());
                    ui.selectable_value(&mut state.framerate, Framerate::Fps25, Framerate::Fps25.label());
                    ui.selectable_value(&mut state.framerate, Framerate::Fps24, Framerate::Fps24.label());
                });
        });

        setting_row(ui, t.aspect_ratio_label, |ui| {
            egui::ComboBox::from_id_salt("aspect_combo")
                .width(200.0)
                .selected_text(state.aspect_ratio.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.aspect_ratio, AspectRatio::Source, AspectRatio::Source.label());
                    ui.selectable_value(&mut state.aspect_ratio, AspectRatio::Ratio16x9, AspectRatio::Ratio16x9.label());
                    ui.selectable_value(&mut state.aspect_ratio, AspectRatio::Ratio4x3, AspectRatio::Ratio4x3.label());
                    ui.selectable_value(&mut state.aspect_ratio, AspectRatio::Ratio1x1, AspectRatio::Ratio1x1.label());
                });
        });
    });

    // ── Subtitle burn-in combined into the same pass ──
    styled_group(ui, |ui| {
        ui.checkbox(&mut state.subtitle_burn_in_convert, t.burn_convert_label);
        if state.subtitle_burn_in_convert {
            ui.add_space(2.0);
            ui.label(RichText::new(t.burn_convert_hint).size(11.0).color(TEXT_MUTED));
            ui.horizontal(|ui| {
                if ui.button(t.select_subtitle).clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Subtitle", &["srt", "vtt", "ass", "ssa"])
                        .pick_file()
                    {
                        let entries = crate::subtitles::parse_srt(&path);
                        state.subtitle_entries = entries;
                        state.subtitle_loaded_path = Some(path.clone());
                        state.subtitle_path = Some(path);
                        state.subtitle_selected = None;
                        // Sub file handy → burn-in-combine defaults ON.
                        state.subtitle_burn_in_convert = true;
                    }
                }
                if let Some(p) = &state.subtitle_path {
                    ui.label(RichText::new(format!("{} ({} sor)", p.file_name().unwrap_or_default().to_string_lossy(), state.subtitle_entries.len())).color(TEXT_MUTED).size(11.0));
                    if ui.button("X").clicked() {
                        state.subtitle_path = None;
                        state.subtitle_entries = Vec::new();
                        state.subtitle_burn_in_convert = false;
                    }
                } else {
                    ui.label(RichText::new(t.no_subtitle).color(TEXT_MUTED));
                }
            });
            if state.subtitle_path.is_none() {
                ui.label(RichText::new(t.no_subtitle).color(WARNING).size(11.0));
            }
        }
    });

    styled_group(ui, |ui| {
        section_header(ui, t.bitrate_control);
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut state.quality_mode, QualityMode::MatchInput, t.match_input);
            ui.radio_value(&mut state.quality_mode, QualityMode::CustomBitrate, t.custom_kbps);
            ui.radio_value(&mut state.quality_mode, QualityMode::TargetFileSize, t.target_mb);
        });

        if state.quality_mode == QualityMode::CustomBitrate {
            ui.add(egui::Slider::new(&mut state.video_bitrate_kbps, 500..=25000).text("kbps"));
        } else if state.quality_mode == QualityMode::TargetFileSize {
            ui.add(egui::Slider::new(&mut state.target_size_mb, 1.0..=8000.0).text("MB"));
            // Context next to the manual MB: original size + a one-click +5%
            // suggestion (bitrate calculators always undershoot), plus the
            // resulting video bitrate for sanity.
            if state.input_size_mb > 0.0 {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("{}", t.target_orig_fmt.replace("{}", &format!("{:.0}", state.input_size_mb))))
                            .color(TEXT_MUTED).size(11.0),
                    );
                    if ui.button(t.target_plus5_btn.replace("{}", &format!("{:.0}", (state.input_size_mb * 1.05).round()))).clicked() {
                        state.target_size_mb = (state.input_size_mb * 1.05).round().max(1.0);
                    }
                });
            }
            ui.label(
                RichText::new(format!("{}", t.target_calc_hint.replace("{}", &state.calculate_target_bitrate().to_string())))
                    .color(TEXT_MUTED).size(11.0),
            );
        } else if state.probe_success {
            ui.label(RichText::new(format!("{} {} kbps", t.target_match_fmt.replace("{}", "").trim(), state.input_bitrate_kbps)).color(crate::theme::TEXT_MUTED));
        }
    });

    styled_group(ui, |ui| {
        section_header(ui, t.audio_label);
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut state.audio_mode, AudioMode::Copy, t.audio_copy);
            ui.radio_value(&mut state.audio_mode, AudioMode::ReEncode, t.audio_aac);
            ui.radio_value(&mut state.audio_mode, AudioMode::Opus, "Opus");
            ui.radio_value(&mut state.audio_mode, AudioMode::Remove, t.audio_mute);
            ui.radio_value(&mut state.audio_mode, AudioMode::Replace, t.audio_replace);
        });

        if state.audio_mode == AudioMode::Replace {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(t.pick_audio).clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Audio", &["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus"]).pick_file() {
                        let dur = crate::ffmpeg::probe_audio_duration(state, &path);
                        state.replace_audio_duration_sec = dur;
                        state.replace_audio_path = Some(path);
                        state.replace_audio_offset_sec = 0.0;
                    }
                }
                if let Some(p) = &state.replace_audio_path {
                    ui.label(RichText::new(format!("{} ({:.1}s)", p.file_name().unwrap_or_default().to_string_lossy(), state.replace_audio_duration_sec)).color(TEXT_MUTED).size(11.0));
                    if ui.button("X").clicked() {
                        state.replace_audio_path = None;
                        state.replace_audio_duration_sec = 0.0;
                        state.replace_audio_offset_sec = 0.0;
                    }
                } else {
                    ui.label(RichText::new(t.replace_no_file).color(WARNING).size(11.0));
                }
            });

            if state.replace_audio_path.is_some() {
                // Signed offset: delay (positive) or skip-into-audio (negative).
                let (lo, hi) = crate::state::replace_offset_limits(
                    state.input_duration_sec,
                    state.replace_audio_duration_sec,
                );
                // CapCut-style draggable audio lane (video timeline scale)
                let res = audio_track(
                    ui,
                    AudioTrackCtx {
                        video_duration: state.input_duration_sec.max(0.001),
                        audio_duration: state.replace_audio_duration_sec,
                        offset_sec: state.replace_audio_offset_sec,
                        position: state.player.position,
                        min_offset: lo,
                    },
                );
                if let Some(v) = res.new_offset {
                    state.replace_audio_offset_sec = v.clamp(lo, hi);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t.replace_offset_label).color(TEXT_MUTED));
                    ui.add(egui::DragValue::new(&mut state.replace_audio_offset_sec).speed(0.05).range(lo..=hi));
                    if ui.button("⏮ 0").clicked() {
                        state.replace_audio_offset_sec = 0.0;
                    }
                });
                ui.add(egui::Slider::new(&mut state.replace_audio_volume, 0.0..=2.0).text(t.replace_volume_label));
                ui.checkbox(&mut state.replace_audio_mix, t.replace_mix_label);
                ui.label(RichText::new(t.replace_mix_hint).color(TEXT_MUTED).size(11.0));
            }
        }

        if state.audio_mode == AudioMode::ReEncode || state.audio_mode == AudioMode::Opus || state.audio_mode == AudioMode::Replace {
            egui::Grid::new("audio_settings_grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                ui.label(t.audio_channels_label);
                ui.horizontal(|ui| {
                    ui.radio_value(&mut state.audio_channels, AudioChannels::Stereo, t.stereo_label);
                    ui.radio_value(&mut state.audio_channels, AudioChannels::Surround51, t.surround_label);
                });
                ui.end_row();

                ui.label(t.audio_bitrate_kbps_label);
                ui.add(egui::Slider::new(&mut state.audio_bitrate_kbps, 64..=320).text("kbps"));
                ui.end_row();
            });
        }
    });
}
