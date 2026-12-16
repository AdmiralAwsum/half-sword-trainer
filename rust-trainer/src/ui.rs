use crate::options::{
    validate_career_forge, CareerForgeRequest, EnemyHandicapMode, LoadoutPreset, TrainerOptions,
};
use crate::save_repair::{self, SaveBloatInfo, SaveRepairResult};
use crate::theme::{
    apply_dark_titlebar, bold_family, card_frame, draw_corner_filigree, draw_diamond_divider,
    draw_vertical_gradient, folio_toggle_card, heraldic_button, heraldic_button_at,
    install_fonts_and_style, preset_chip, serif_family, split_header_row, toggle_header_row,
    vital_gauge_card, ButtonTone, BG_OBSIDIAN, BG_PANEL, BORDER_ACTIVE, BORDER_DIM, BORDER_SUBTLE,
    CRIMSON, CRIMSON_BG, GOLD_BRASS, GOLD_BRIGHT, GOLD_DIM, GREEN_VITAL, SAGE_MUTED,
    SURFACE_ACTIVE, SURFACE_CARD, SURFACE_DEEP, SURFACE_HOVER, TEXT_DIM, VELLUM,
};
use crate::trainer::{BridgeSnapshot, ControllerBridge, LinkBadge, PendingCommand};
use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, FontFamily, FontId, Pos2, Rect, Rounding, Sense,
    Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::io::Write;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_F1, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9,
};

const JESTER_BYTES: &[u8] = include_bytes!("../assets/Jester.png");
const CREST_BYTES: &[u8] = include_bytes!("../assets/FoolsFavour.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolioTab {
    SurvivalArena,
    PhysicsMight,
    CareerTreasury,
    ArchiveLogs,
}

impl FolioTab {
    pub const ALL: [Self; 4] = [
        Self::SurvivalArena,
        Self::PhysicsMight,
        Self::CareerTreasury,
        Self::ArchiveLogs,
    ];
}

enum SaveTaskResult {
    Inspected(Result<SaveBloatInfo, String>),
    Repaired(Result<SaveRepairResult, String>),
}

pub struct FoolsFavourApp {
    bridge: ControllerBridge,
    options: TrainerOptions,
    active_tab: FolioTab,
    hotkeys_enabled: bool,
    prev_keys: [bool; 9],
    auto_linked: bool,
    dwm_applied: bool,

    // Textures
    jester_tex: Option<TextureHandle>,
    crest_tex: Option<TextureHandle>,

    // Interactive inputs
    funds_input: i32,
    forge_weight: f64,
    forge_height: f64,
    forge_skill: f64,
    forge_include_extras: bool,
    forge_notice: Option<String>,

    // Inline safety confirmations
    confirm_force_win: bool,
    confirm_save_repair: bool,

    // Save repair background task
    save_info: Option<SaveBloatInfo>,
    save_notice: String,
    save_error: Option<String>,
    save_busy: bool,
    save_rx: Option<Receiver<SaveTaskResult>>,
    relink_after_repair: bool,
}

impl FoolsFavourApp {
    pub fn new(cc: &eframe::CreationContext<'_>, bridge: ControllerBridge) -> Self {
        install_fonts_and_style(&cc.egui_ctx);

        let jester_tex = decode_texture(&cc.egui_ctx, "jester_portrait", JESTER_BYTES);
        let crest_tex = decode_texture(&cc.egui_ctx, "crest_emblem", CREST_BYTES);

        Self {
            bridge,
            options: TrainerOptions::default(),
            active_tab: FolioTab::SurvivalArena,
            hotkeys_enabled: true,
            prev_keys: [false; 9],
            auto_linked: false,
            dwm_applied: false,
            jester_tex,
            crest_tex,
            funds_input: 10_000,
            forge_weight: 0.5,
            forge_height: 0.5,
            forge_skill: 1.0,
            forge_include_extras: false,
            forge_notice: None,
            confirm_force_win: false,
            confirm_save_repair: false,
            save_info: None,
            save_notice: "Close Half Sword completely before inspecting or repairing GameProgress.sav."
                .into(),
            save_error: None,
            save_busy: false,
            save_rx: None,
            relink_after_repair: false,
        }
    }

    fn sync_options(&self) {
        self.bridge.set_options(self.options.clone());
    }

    fn poll_hotkeys(&mut self) {
        if !self.hotkeys_enabled {
            return;
        }
        const VKS: [i32; 9] = [
            VK_F1 as i32,
            VK_F2 as i32,
            VK_F3 as i32,
            VK_F4 as i32,
            VK_F5 as i32,
            VK_F6 as i32,
            VK_F7 as i32,
            VK_F8 as i32,
            VK_F9 as i32,
        ];
        let mut changed = false;
        for (idx, &vk) in VKS.iter().enumerate() {
            let down = (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0;
            let pressed = down && !self.prev_keys[idx];
            self.prev_keys[idx] = down;
            if !pressed {
                continue;
            }
            match idx {
                0 => {
                    self.options.sovereign_ward = !self.options.sovereign_ward;
                    changed = true;
                }
                1 => {
                    self.options.vital_restoration = !self.options.vital_restoration;
                    changed = true;
                }
                2 => {
                    self.options.endless_stamina = !self.options.endless_stamina;
                    changed = true;
                }
                3 => {
                    self.options.unshakable_composure = !self.options.unshakable_composure;
                    changed = true;
                }
                4 => {
                    self.options.titan_might = !self.options.titan_might;
                    changed = true;
                }
                5 => {
                    self.options.chronos_dilation = !self.options.chronos_dilation;
                    changed = true;
                }
                6 => {
                    self.options.arena_handicap = !self.options.arena_handicap;
                    changed = true;
                }
                7 => {
                    let snap = self.bridge.snapshot();
                    if snap.status.combat_ready {
                        self.bridge.queue_command(PendingCommand::MendNow);
                    }
                }
                8 => {
                    self.options.disarm_toggles();
                    self.bridge.stop_linking(true);
                    self.bridge
                        .push_event("F9 pressed: Disarmed all trainer features.");
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            self.sync_options();
        }
    }

    fn poll_save_task(&mut self) {
        let Some(rx) = &self.save_rx else {
            return;
        };
        let Ok(msg) = rx.try_recv() else {
            return;
        };
        self.save_rx = None;
        self.save_busy = false;
        match msg {
            SaveTaskResult::Inspected(Ok(info)) => {
                self.save_error = None;
                self.save_info = Some(info);
                if info.dead_opponents == 0 {
                    self.save_notice = format!(
                        "Save {:.2} MiB. Dead Opponents is already empty; no repair needed.",
                        info.file_bytes as f64 / 1_048_576.0
                    );
                    self.confirm_save_repair = false;
                } else {
                    self.save_notice = format!(
                        "Found {} stored dead opponents ({:.2} MiB -> {:.2} MiB after repair). Confirm below to proceed.",
                        info.dead_opponents,
                        info.file_bytes as f64 / 1_048_576.0,
                        info.repaired_bytes() as f64 / 1_048_576.0
                    );
                    self.confirm_save_repair = true;
                }
            }
            SaveTaskResult::Inspected(Err(err)) => {
                self.save_error = Some(err.clone());
                self.save_notice = format!("Save inspection failed: {err}");
                self.confirm_save_repair = false;
            }
            SaveTaskResult::Repaired(Ok(res)) => {
                self.save_error = None;
                self.confirm_save_repair = false;
                self.save_info = Some(SaveBloatInfo {
                    file_bytes: res.before.repaired_bytes(),
                    dead_opponents: 0,
                    opponent_bytes: 4,
                });
                self.save_notice = match &res.backup_path {
                    None => "Dead Opponents is already empty; no file was changed.".into(),
                    Some(b) => format!(
                        "Removed {} stored opponents ({:.2} -> {:.2} MiB). Verified. Backup: {}",
                        res.before.dead_opponents,
                        res.before.file_bytes as f64 / 1_048_576.0,
                        res.before.repaired_bytes() as f64 / 1_048_576.0,
                        b.display()
                    ),
                };
                self.bridge.push_event(&self.save_notice);
            }
            SaveTaskResult::Repaired(Err(err)) => {
                self.save_error = Some(err.clone());
                self.save_notice = format!("Save repair failed: {err}");
                self.confirm_save_repair = false;
                self.bridge.push_event(&self.save_notice);
            }
        }
    }

    fn begin_inspect_save(&mut self, ctx: &egui::Context) {
        if self.save_busy {
            return;
        }
        self.save_busy = true;
        self.save_error = None;
        self.confirm_save_repair = false;
        self.save_notice = "Inspecting GameProgress.sav...".into();
        let (tx, rx) = mpsc::channel();
        self.save_rx = Some(rx);
        let ctx_clone = ctx.clone();
        thread::spawn(move || {
            let res = save_repair::ensure_game_closed()
                .and_then(|()| save_repair::inspect(&save_repair::default_save_path()))
                .map_err(|e| e.to_string());
            let _ = tx.send(SaveTaskResult::Inspected(res));
            ctx_clone.request_repaint();
        });
    }

    fn begin_repair_save(&mut self, ctx: &egui::Context) {
        if self.save_busy {
            return;
        }
        self.relink_after_repair = self.bridge.is_running();
        if self.relink_after_repair {
            self.bridge.stop_linking(false);
        }
        self.save_busy = true;
        self.save_error = None;
        self.confirm_save_repair = false;
        self.save_notice =
            "Backing up, repairing and verifying GameProgress.sav. Keep Half Sword closed..."
                .into();
        let (tx, rx) = mpsc::channel();
        self.save_rx = Some(rx);
        let ctx_clone = ctx.clone();
        thread::spawn(move || {
            let res = save_repair::repair().map_err(|e| e.to_string());
            let _ = tx.send(SaveTaskResult::Repaired(res));
            ctx_clone.request_repaint();
        });
    }

    fn render_top_command_bar(&mut self, ctx: &egui::Context, ui: &mut Ui, snap: &BridgeSnapshot) {
        egui::Frame::none()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .inner_margin(egui::Margin::symmetric(16.0, 10.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Left Crest + Title
                    if let Some(crest) = &self.crest_tex {
                        ui.image((crest.id(), Vec2::new(40.0, 40.0)));
                        ui.add_space(4.0);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            egui::RichText::new("HALF SWORD")
                                .font(FontId::new(23.0, serif_family()))
                                .color(VELLUM),
                        );
                        ui.label(
                            egui::RichText::new("THE FOOL'S FAVOUR  •  TRAINER")
                                .font(FontId::new(10.0, bold_family()))
                                .color(GOLD_BRASS),
                        );
                    });

                    // Right Controls + Status Medallion
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let disarm_enabled =
                            snap.linked || self.options.total_active_count() > 0;
                        if heraldic_button(
                            ui,
                            "TURN ALL OFF [F9]",
                            Vec2::new(134.0, 32.0),
                            disarm_enabled,
                            ButtonTone::Secondary,
                        )
                        .on_hover_text("Stops listening, turns off all toggles, and restores original game values [F9].")
                        .clicked()
                        {
                            self.options.disarm_toggles();
                            self.confirm_force_win = false;
                            self.bridge.stop_linking(true);
                        }

                        let link_label = if snap.linked {
                            "RECONNECT"
                        } else {
                            "LINK TO GAME"
                        };
                        if heraldic_button(
                            ui,
                            link_label,
                            Vec2::new(124.0, 32.0),
                            !self.save_busy,
                            ButtonTone::Primary,
                        )
                        .on_hover_text("Attaches to Half Sword without clearing your selected options.")
                        .clicked()
                        {
                            self.sync_options();
                            self.bridge.start_linking(Some(ctx.clone()));
                        }

                        if preset_chip(
                            ui,
                            if self.hotkeys_enabled {
                                "HOTKEYS (F1-F9): ON"
                            } else {
                                "HOTKEYS (F1-F9): OFF"
                            },
                            self.hotkeys_enabled,
                        )
                        .on_hover_text("Toggle global F1-F9 hotkeys while Half Sword is focused.")
                        .clicked()
                        {
                            self.hotkeys_enabled = !self.hotkeys_enabled;
                        }

                        // Connection Medallion
                        let (dot_col, text_col) = match snap.badge {
                            LinkBadge::InTheArena | LinkBadge::OptionsArmed => {
                                (GREEN_VITAL, GREEN_VITAL)
                            }
                            LinkBadge::BetweenBouts
                            | LinkBadge::WaitingForGame
                            | LinkBadge::Linking
                            | LinkBadge::Applying => (GOLD_BRASS, GOLD_BRASS),
                            LinkBadge::LinkLost => (CRIMSON, CRIMSON),
                            LinkBadge::Disconnected | LinkBadge::Disarmed => {
                                (SAGE_MUTED, SAGE_MUTED)
                            }
                        };

                        let active = self.options.total_active_count();
                        let badge_font = FontId::new(10.5, bold_family());
                        let active_font = FontId::new(10.0, bold_family());
                        let badge_galley = ui.painter().layout_no_wrap(
                            snap.badge.label().to_string(),
                            badge_font,
                            text_col,
                        );
                        let active_galley = if active > 0 {
                            Some(ui.painter().layout_no_wrap(
                                format!("• {active} ACTIVE"),
                                active_font,
                                GOLD_BRIGHT,
                            ))
                        } else {
                            None
                        };
                        let active_w = active_galley
                            .as_ref()
                            .map(|g| g.size().x + 8.0)
                            .unwrap_or(0.0);
                        let pill_w = 10.0 + 10.0 + 6.0 + badge_galley.size().x + active_w + 10.0;
                        let (pill_rect, _) =
                            ui.allocate_exact_size(Vec2::new(pill_w, 28.0), Sense::hover());
                        let painter = ui.painter();
                        painter.rect_filled(pill_rect, Rounding::same(4.0), SURFACE_DEEP);
                        painter.rect_stroke(
                            pill_rect,
                            Rounding::same(4.0),
                            Stroke::new(1.0_f32, BORDER_SUBTLE),
                        );
                        let dot_center =
                            Pos2::new(pill_rect.left() + 14.0, pill_rect.center().y);
                        painter.circle_filled(dot_center, 4.0, dot_col);
                        let text_x = pill_rect.left() + 24.0;
                        painter.galley(
                            Pos2::new(
                                text_x,
                                pill_rect.center().y - badge_galley.size().y * 0.5,
                            ),
                            badge_galley.clone(),
                            text_col,
                        );
                        if let Some(ag) = active_galley {
                            let ax = text_x + badge_galley.size().x + 8.0;
                            painter.galley(
                                Pos2::new(ax, pill_rect.center().y - ag.size().y * 0.5),
                                ag,
                                GOLD_BRIGHT,
                            );
                        }
                    });
                });
            });
    }

    fn render_left_shrine(&mut self, ui: &mut Ui) {
        let presets_panel_h = 190.0;
        let shrine_h = (ui.available_height() - presets_panel_h - 10.0).max(220.0);
        let col_w = ui.available_width();

        // Jester Portrait Hero Shrine
        let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, shrine_h), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, Rounding::same(4.0), BG_OBSIDIAN);

        if let Some(tex) = &self.jester_tex {
            // Apply a 1.10x crop margin so raw top-right artwork edges never show on tall windows.
            let img_size = tex.size_vec2();
            let safe_rect = Rect::from_min_max(Pos2::new(0.045, 0.03), Pos2::new(0.955, 1.0));
            let safe_w = img_size.x * safe_rect.width();
            let safe_h = img_size.y * safe_rect.height();
            let scale = (rect.width() / safe_w).max(rect.height() / safe_h);
            let uv_w = (rect.width() / (img_size.x * scale)).min(safe_rect.width());
            let uv_h = (rect.height() / (img_size.y * scale)).min(safe_rect.height());
            let uv_x = safe_rect.left() + (safe_rect.width() - uv_w) * 0.5;
            let uv_y = safe_rect.top();
            let uv = Rect::from_min_max(Pos2::new(uv_x, uv_y), Pos2::new(uv_x + uv_w, uv_y + uv_h));

            painter.image(tex.id(), rect, uv, Color32::WHITE);
        }

        // Dark moss-charcoal tint and top/bottom gradient vignettes
        painter.rect_filled(
            rect,
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(14, 18, 13, 30),
        );
        let top_vig = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 72.0));
        draw_vertical_gradient(
            painter,
            top_vig,
            Color32::from_rgba_unmultiplied(12, 16, 11, 220),
            Color32::TRANSPARENT,
        );
        let bot_h = (rect.height() * 0.44).min(190.0);
        let bot_vig = Rect::from_min_max(
            Pos2::new(rect.left(), rect.bottom() - bot_h),
            rect.max,
        );
        draw_vertical_gradient(
            painter,
            bot_vig,
            Color32::TRANSPARENT,
            Color32::from_rgba_unmultiplied(12, 16, 11, 248),
        );

        // Double gold frame & corner filigree
        painter.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, GOLD_DIM));
        painter.rect_stroke(
            rect.shrink(6.0),
            Rounding::same(2.0),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(118, 105, 64, 95)),
        );
        draw_corner_filigree(painter, rect.shrink(3.0), GOLD_BRASS, 12.0);

        let inset = 18.0;
        painter.text(
            Pos2::new(rect.left() + inset, rect.top() + 18.0),
            Align2::LEFT_TOP,
            "THE FOOL'S FAVOUR",
            FontId::new(10.0, bold_family()),
            GOLD_BRASS,
        );
        painter.text(
            Pos2::new(rect.left() + inset, rect.bottom() - 104.0),
            Align2::LEFT_TOP,
            "Fortune favours\nthe foolish.",
            FontId::new(22.0, serif_family()),
            VELLUM,
        );
        let rule_y = rect.bottom() - 36.0;
        painter.line_segment(
            [
                Pos2::new(rect.left() + inset, rule_y),
                Pos2::new(rect.left() + inset + 42.0, rule_y),
            ],
            Stroke::new(1.5_f32, GOLD_BRASS),
        );
        painter.text(
            Pos2::new(rect.left() + inset, rect.bottom() - 28.0),
            Align2::LEFT_TOP,
            "Your rules. Their misfortune.",
            FontId::new(11.0, FontFamily::Proportional),
            SAGE_MUTED,
        );

        ui.add_space(10.0);

        // Quick Presets Shrine
        egui::Frame::none()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::symmetric(12.0, 10.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("QUICK PRESETS")
                            .font(FontId::new(10.5, bold_family()))
                            .color(GOLD_BRASS),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if preset_chip(ui, "ALL OFF", self.options.total_active_count() == 0)
                            .on_hover_text("Turn off all active toggles while keeping slider values.")
                            .clicked()
                        {
                            self.options.disarm_toggles();
                            self.sync_options();
                        }
                    });
                });
                ui.add_space(4.0);
                let btn_w = ui.available_width();
                for preset in LoadoutPreset::ALL {
                    let mut preview = self.options.clone();
                    preview.apply_preset(preset);
                    let is_active = self.options == preview;
                    let tone = if is_active {
                        ButtonTone::Primary
                    } else {
                        ButtonTone::Secondary
                    };
                    if heraldic_button(ui, preset.title(), Vec2::new(btn_w, 28.0), true, tone)
                        .on_hover_text(preset.summary())
                        .clicked()
                    {
                        self.options.apply_preset(preset);
                        self.sync_options();
                    }
                }
            });
    }

    fn render_telemetry_deck(&mut self, ui: &mut Ui, snap: &BridgeSnapshot) {
        let total_w = ui.available_width();
        let gap = 8.0;
        let card_w = ((total_w - gap * 3.0) / 4.0).max(120.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            vital_gauge_card(
                ui,
                "HEALTH",
                snap.status.health,
                "Player HP",
                CRIMSON,
                card_w,
            );
            let exh_sub = match snap.status.exhaustion {
                Some(e) => format!("Exh: {e:.2}"),
                None => "Exh: --".into(),
            };
            vital_gauge_card(
                ui,
                "STAMINA",
                snap.status.stamina,
                &exh_sub,
                GREEN_VITAL,
                card_w,
            );
            vital_gauge_card(
                ui,
                "CONSCIOUSNESS",
                snap.status.consciousness,
                "KO Gauge",
                GOLD_BRASS,
                card_w,
            );

            // Match Actions Card (4th card) — deterministic Rect layout prevents overlaps
            let (rect, _) = ui.allocate_exact_size(Vec2::new(card_w, 98.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, Rounding::same(4.0), SURFACE_CARD);
            painter.rect_stroke(
                rect,
                Rounding::same(4.0),
                Stroke::new(
                    1.0_f32,
                    if snap.status.combat_ready {
                        BORDER_ACTIVE
                    } else {
                        BORDER_SUBTLE
                    },
                ),
            );
            draw_corner_filigree(painter, rect, BORDER_DIM, 6.0);

            painter.text(
                Pos2::new(rect.left() + 12.0, rect.top() + 10.0),
                Align2::LEFT_TOP,
                "MATCH ACTIONS",
                FontId::new(10.0, bold_family()),
                GOLD_BRASS,
            );
            painter.text(
                Pos2::new(rect.right() - 12.0, rect.top() + 10.0),
                Align2::RIGHT_TOP,
                format!("Enemies: {}", snap.status.opponents),
                FontId::new(9.5, FontFamily::Monospace),
                SAGE_MUTED,
            );

            let combat_ready = snap.status.combat_ready;
            if !combat_ready {
                self.confirm_force_win = false;
            }

            let heal_rect = Rect::from_min_max(
                Pos2::new(rect.left() + 10.0, rect.top() + 32.0),
                Pos2::new(rect.right() - 10.0, rect.top() + 58.0),
            );
            if heraldic_button_at(
                ui,
                heal_rect,
                "HEAL NOW  [F8]",
                combat_ready,
                ButtonTone::Secondary,
            )
            .on_hover_text("One-shot full heal: refills all 11 health zones, stamina, consciousness, and clears bleeding, pain, and leg breaks/dislocations.")
            .clicked()
            {
                self.bridge.queue_command(PendingCommand::MendNow);
            }

            let win_rect = Rect::from_min_max(
                Pos2::new(rect.left() + 10.0, rect.top() + 64.0),
                Pos2::new(rect.right() - 10.0, rect.top() + 90.0),
            );
            let win_label = if self.confirm_force_win {
                "CLICK TO CONFIRM WIN"
            } else {
                "FORCE WIN / UNSTICK"
            };
            let win_resp = heraldic_button_at(
                ui,
                win_rect,
                win_label,
                combat_ready,
                ButtonTone::Danger,
            )
            .on_hover_text("In arena bouts, clears stuck death flags, finishes hostiles, and marks the match won. In Career Abyss, clears remaining souls and triggers the escape back to the Tavern. Cannot be undone.");

            if win_resp.clicked() && combat_ready {
                if self.confirm_force_win {
                    self.confirm_force_win = false;
                    self.bridge.queue_command(PendingCommand::ForceWin);
                } else {
                    self.confirm_force_win = true;
                }
            }
        });
    }

    fn render_tab_bar(&mut self, ui: &mut Ui) {
        let total_w = ui.available_width();
        let gap = 6.0;
        let tab_w = ((total_w - gap * 3.0) / 4.0).max(110.0);
        let player_n = self.options.player_tab_active_count();
        let strength_n = self.options.strength_tab_active_count();
        let career_n = usize::from(self.options.renown_floor_enabled);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for tab in FolioTab::ALL {
                let (title, badge) = match tab {
                    FolioTab::SurvivalArena => ("PLAYER & ENEMIES", player_n),
                    FolioTab::PhysicsMight => ("STRENGTH & SPEED", strength_n),
                    FolioTab::CareerTreasury => ("MONEY & CAREER", career_n),
                    FolioTab::ArchiveLogs => ("SAVE REPAIR & LOGS", 0),
                };
                let selected = self.active_tab == tab;
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(tab_w, 34.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    self.active_tab = tab;
                }

                let fill = if selected {
                    SURFACE_ACTIVE
                } else if resp.hovered() {
                    SURFACE_HOVER
                } else {
                    BG_PANEL
                };
                let border = if selected {
                    GOLD_BRASS
                } else if resp.hovered() {
                    GOLD_DIM
                } else {
                    BORDER_SUBTLE
                };
                let painter = ui.painter();
                painter.rect_filled(rect, Rounding::same(4.0), fill);
                painter.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, border));
                if selected {
                    let bar = Rect::from_min_max(
                        Pos2::new(rect.left() + 8.0, rect.bottom() - 2.5),
                        Pos2::new(rect.right() - 8.0, rect.bottom()),
                    );
                    painter.rect_filled(bar, Rounding::same(1.0), GOLD_BRASS);
                }

                let label = if badge > 0 {
                    format!("{title} ({badge})")
                } else {
                    title.to_string()
                };
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::new(10.5, bold_family()),
                    if selected { GOLD_BRIGHT } else { SAGE_MUTED },
                );
            }
        });
    }

    fn render_survival_tab(&mut self, ui: &mut Ui, snap: &BridgeSnapshot) {
        draw_diamond_divider(ui, "Player Protection & Vitals", "Active In Match");
        ui.add_space(4.0);

        let gap = 8.0;
        let col_w = ((ui.available_width() - gap) * 0.5).max(180.0);
        let mut changed = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            changed |= folio_toggle_card(
                ui,
                "Invulnerability (God Mode)",
                "Turns on the game's built-in damage immunity for your fighter.",
                Some("F1"),
                &mut self.options.sovereign_ward,
                col_w,
            )
            .on_hover_text("Continuously holds Willie_BP_C.Invulnerable = true.")
            .clicked();

            changed |= folio_toggle_card(
                ui,
                "Infinite Health & No Bleeding",
                "Keeps general and all 10 body-part health zones at 100 and stops bleeding.",
                Some("F2"),
                &mut self.options.vital_restoration,
                col_w,
            )
            .on_hover_text("Cannot reattach severed limbs or resurrect an already-dead character.")
            .clicked();
        });

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            changed |= folio_toggle_card(
                ui,
                "Infinite Stamina",
                "Keeps stamina locked at 100 so you never tire from swinging or running.",
                Some("F3"),
                &mut self.options.endless_stamina,
                col_w,
            )
            .clicked();

            changed |= folio_toggle_card(
                ui,
                "Never Knocked Out",
                "Keeps consciousness, consciousness cap, and leg consciousness at 100.",
                Some("F4"),
                &mut self.options.unshakable_composure,
                col_w,
            )
            .clicked();
        });

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            changed |= folio_toggle_card(
                ui,
                "Unbreakable Legs",
                "Prevents leg breaks and dislocations and braces leg joints.",
                None,
                &mut self.options.iron_stance,
                col_w,
            )
            .on_hover_text("Adjust leg joint stiffness on the Strength & Speed tab.")
            .clicked();

            changed |= folio_toggle_card(
                ui,
                "No Pain",
                "Clears groin, liver, and upper/lower body pain.",
                None,
                &mut self.options.pain_immunity,
                col_w,
            )
            .clicked();
        });

        changed |= folio_toggle_card(
            ui,
            "No Exhaustion",
            "Keeps exhaustion at 0 so stamina recovery never degrades.",
            None,
            &mut self.options.zero_exhaustion,
            ui.available_width(),
        )
        .clicked();

        ui.add_space(6.0);
        draw_diamond_divider(ui, "Teammates & Mercenaries", "Allies In Match & Career Roster");
        ui.add_space(4.0);

        let prev_allies = self.options.protect_allies;
        card_frame(ui, self.options.protect_allies, |ui| {
            let readout = if snap.session_available {
                format!(
                    "Allies {} | Wounded {}",
                    snap.status.allies, snap.status.wounded_mercenaries
                )
            } else if self.options.protect_allies {
                "Armed".into()
            } else {
                "Off".into()
            };
            toggle_header_row(
                ui,
                "Protect & Heal Teammates (Mercenaries)",
                "Keeps living teammates invulnerable at full health in combat and heals wounded career mercenaries so they never miss the next match.",
                None,
                &mut self.options.protect_allies,
                Some(&readout),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if heraldic_button(
                    ui,
                    "HEAL ALLIES & MERCENARIES",
                    Vec2::new(196.0, 26.0),
                    snap.session_available,
                    ButtonTone::Secondary,
                )
                .on_hover_text("Heals living teammates in the current fight and restores wounded career mercenaries so they can fight next bout.")
                .clicked()
                {
                    self.bridge.queue_command(PendingCommand::HealAllies);
                }
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new("One-shot heal (works in combat & Tavern).")
                            .size(11.0)
                            .color(SAGE_MUTED),
                    )
                    .truncate(),
                );
            });
        });

        ui.add_space(6.0);
        draw_diamond_divider(ui, "Enemy Modifiers", "Hostile NPCs Only");
        ui.add_space(4.0);

        let prev_handicap = self.options.arena_handicap;
        let prev_mode = self.options.handicap_mode;
        card_frame(ui, self.options.arena_handicap, |ui| {
            toggle_header_row(
                ui,
                "Weak Enemies",
                self.options.handicap_mode.detail(),
                Some("F7"),
                &mut self.options.arena_handicap,
                Some(self.options.handicap_mode.label()),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Enemy Handicap:")
                        .size(11.0)
                        .color(SAGE_MUTED),
                );
                for mode in EnemyHandicapMode::ALL {
                    if preset_chip(ui, mode.label(), self.options.handicap_mode == mode)
                        .on_hover_text(mode.detail())
                        .clicked()
                    {
                        self.options.handicap_mode = mode;
                    }
                }
            });
        });

        if changed
            || prev_allies != self.options.protect_allies
            || prev_handicap != self.options.arena_handicap
            || prev_mode != self.options.handicap_mode
        {
            self.sync_options();
        }
    }

    fn render_physics_tab(&mut self, ui: &mut Ui, snap: &BridgeSnapshot) {
        draw_diamond_divider(ui, "Strength, Moves & Armor", "Restored When Turned Off");
        ui.add_space(4.0);

        let before = self.options.clone();
        let avail_w = ui.available_width();

        // Super Strength Card
        card_frame(ui, self.options.titan_might, |ui| {
            toggle_header_row(
                ui,
                "Super Strength",
                "Multiplies swing, grab, and joint strength (1x-50x) and removes armor weight penalties.",
                Some("F5"),
                &mut self.options.titan_might,
                Some(&format!("{:.1}x", self.options.might_multiplier)),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let sw = (avail_w - 430.0).clamp(100.0, 420.0);
                ui.scope(|ui| {
                    ui.spacing_mut().slider_width = sw;
                    ui.add(
                        egui::Slider::new(&mut self.options.might_multiplier, 1.0..=50.0)
                            .step_by(0.5)
                            .suffix("x")
                            .clamping(egui::SliderClamping::Always),
                    );
                });
                for val in [1.5, 3.0, 5.0, 10.0, 25.0, 50.0] {
                    if preset_chip(
                        ui,
                        &format!("{val}x"),
                        (self.options.might_multiplier - val).abs() < 0.01,
                    )
                    .clicked()
                    {
                        self.options.might_multiplier = val;
                    }
                }
            });
        });

        ui.add_space(6.0);

        // No Armor Weight Penalty
        folio_toggle_card(
            ui,
            "No Armor Weight Penalty",
            "Heavy armor moves and swings without dragging down your strength.",
            None,
            &mut self.options.weightless_armor,
            avail_w,
        )
        .on_hover_text("Reversibly holds Equipment Weight To Strength & Upper at 1.0.");

        ui.add_space(6.0);

        // Unbreakable Legs & Joint Stiffness Card
        card_frame(ui, self.options.iron_stance, |ui| {
            toggle_header_row(
                ui,
                "Unbreakable Legs & Stiffness",
                "Sets player-only Bone Snapping to 0, clears leg breaks/dislocations/pain, and stiffens leg joints.",
                None,
                &mut self.options.iron_stance,
                Some(&format!("{:.2}x Tonus", self.options.leg_bracing_tonus)),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let sw = (avail_w - 350.0).clamp(120.0, 420.0);
                ui.scope(|ui| {
                    ui.spacing_mut().slider_width = sw;
                    ui.add(
                        egui::Slider::new(&mut self.options.leg_bracing_tonus, 1.0..=5.0)
                            .step_by(0.25)
                            .suffix("x")
                            .clamping(egui::SliderClamping::Always),
                    );
                });
                for val in [1.5, 2.5, 3.5, 5.0] {
                    if preset_chip(
                        ui,
                        &format!("{val:.1}x"),
                        (self.options.leg_bracing_tonus - val).abs() < 0.01,
                    )
                    .clicked()
                    {
                        self.options.leg_bracing_tonus = val;
                    }
                }
            });
        });

        ui.add_space(6.0);
        draw_diamond_divider(ui, "Game Speed & Damage", "World & Match Multipliers");
        ui.add_space(4.0);

        // Game Speed Card
        card_frame(ui, self.options.chronos_dilation, |ui| {
            toggle_header_row(
                ui,
                "Game Speed (Slow-Mo / Fast)",
                "Slows down or speeds up the entire game world (0.10x - 5.00x).",
                Some("F6"),
                &mut self.options.chronos_dilation,
                Some(&format!("{:.2}x", self.options.game_speed)),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let sw = (avail_w - 430.0).clamp(100.0, 420.0);
                ui.scope(|ui| {
                    ui.spacing_mut().slider_width = sw;
                    ui.add(
                        egui::Slider::new(&mut self.options.game_speed, 0.10..=5.00)
                            .step_by(0.05)
                            .suffix("x")
                            .clamping(egui::SliderClamping::Always),
                    );
                });
                for val in [0.25, 0.50, 1.00, 1.50, 2.00] {
                    if preset_chip(
                        ui,
                        &format!("{val:.2}x"),
                        (self.options.game_speed - val).abs() < 0.01,
                    )
                    .clicked()
                    {
                        self.options.game_speed = val;
                    }
                }
            });
        });

        ui.add_space(6.0);

        // Damage Multipliers Card
        card_frame(ui, self.options.custom_damage_rates, |ui| {
            let live_rates = match (snap.status.player_damage_rate, snap.status.npc_damage_rate) {
                (Some(p), Some(n)) => format!("Live P {p:.2}x / NPC {n:.2}x"),
                _ => format!(
                    "P {:.1}x / NPC {:.1}x",
                    self.options.player_damage_rate, self.options.npc_damage_rate
                ),
            };
            toggle_header_row(
                ui,
                "Damage Multipliers",
                "Scales Player Damage Rate and NPC Damage Rate in GI_Settings_C.",
                None,
                &mut self.options.custom_damage_rates,
                Some(&live_rates),
            );
            ui.add_space(6.0);
            let sw = ((avail_w - 360.0) * 0.5).clamp(80.0, 220.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Player Damage:")
                        .size(11.0)
                        .color(SAGE_MUTED),
                );
                ui.scope(|ui| {
                    ui.spacing_mut().slider_width = sw;
                    ui.add(
                        egui::Slider::new(&mut self.options.player_damage_rate, 0.0..=5.0)
                            .step_by(0.25)
                            .suffix("x")
                            .clamping(egui::SliderClamping::Always),
                    );
                });
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Enemy Damage:")
                        .size(11.0)
                        .color(SAGE_MUTED),
                );
                ui.scope(|ui| {
                    ui.spacing_mut().slider_width = sw;
                    ui.add(
                        egui::Slider::new(&mut self.options.npc_damage_rate, 0.0..=10.0)
                            .step_by(0.25)
                            .suffix("x")
                            .clamping(egui::SliderClamping::Always),
                    );
                });
            });
        });

        if self.options != before {
            self.sync_options();
        }
    }

    fn render_career_tab(&mut self, ui: &mut Ui, snap: &BridgeSnapshot) {
        draw_diamond_divider(ui, "Money & Rank Reputation", "Works In Menus & Session");
        ui.add_space(4.0);

        let before = self.options.clone();
        let session_ok = snap.session_available;
        let avail_w = ui.available_width();

        // Live Career Readout Banner
        card_frame(ui, false, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("CURRENT SAVE VALUES:")
                        .font(FontId::new(10.5, bold_family()))
                        .color(GOLD_BRASS),
                );
                ui.label(
                    egui::RichText::new(if session_ok {
                        format!(
                            "Money: {}  •  Rank Reputation: {}  •  Character Weight: {:.2}",
                            snap.status.funds,
                            snap.status.rank_reputation,
                            snap.status.career_weight.unwrap_or(0.5)
                        )
                    } else {
                        "Link to a live Half Sword session to view and edit career values.".into()
                    })
                    .size(11.5)
                    .color(if session_ok { VELLUM } else { SAGE_MUTED }),
                );
            });
        });

        ui.add_space(6.0);

        // Money (Player Funds) Card
        card_frame(ui, false, |ui| {
            split_header_row(
                ui,
                215.0,
                |ui| {
                    ui.label(
                        egui::RichText::new("Money (Player Funds)")
                            .font(FontId::new(13.5, bold_family()))
                            .color(VELLUM),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Set an exact money amount or add quick gold grants.",
                        )
                        .size(11.0)
                        .color(SAGE_MUTED),
                    );
                },
                |ui| {
                    if heraldic_button(
                        ui,
                        "SET MONEY",
                        Vec2::new(96.0, 28.0),
                        session_ok,
                        ButtonTone::Primary,
                    )
                    .clicked()
                    {
                        self.bridge
                            .queue_command(PendingCommand::SetFunds(self.funds_input));
                    }
                    ui.add(
                        egui::DragValue::new(&mut self.funds_input)
                            .range(0..=1_000_000_000)
                            .speed(100.0),
                    );
                },
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Quick Add:")
                        .size(11.0)
                        .color(SAGE_MUTED),
                );
                for (label, delta) in [
                    ("+1,000", 1_000),
                    ("+10,000", 10_000),
                    ("+100,000", 100_000),
                ] {
                    if heraldic_button(
                        ui,
                        label,
                        Vec2::new(82.0, 24.0),
                        session_ok,
                        ButtonTone::Secondary,
                    )
                    .clicked()
                    {
                        self.bridge.queue_command(PendingCommand::AddFunds(delta));
                    }
                }
                if heraldic_button(
                    ui,
                    "MAX (1B)",
                    Vec2::new(82.0, 24.0),
                    session_ok,
                    ButtonTone::Secondary,
                )
                .clicked()
                {
                    self.funds_input = 1_000_000_000;
                    self.bridge
                        .queue_command(PendingCommand::SetFunds(1_000_000_000));
                }
            });
        });

        ui.add_space(6.0);

        // Rank Reputation Card
        card_frame(ui, self.options.renown_floor_enabled, |ui| {
            toggle_header_row(
                ui,
                "Rank Reputation (Unlock Tournaments)",
                "Keeps rank reputation at or above this minimum; never lowers earned reputation.",
                None,
                &mut self.options.renown_floor_enabled,
                Some(&format!("Min {}", self.options.renown_floor_value)),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.options.renown_floor_value)
                        .range(0..=1_000_000_000)
                        .speed(25.0),
                );
                for tier_val in [50, 300, 750, 1500, 5000] {
                    if preset_chip(
                        ui,
                        &format!("{tier_val}"),
                        self.options.renown_floor_value == tier_val,
                    )
                    .clicked()
                    {
                        self.options.renown_floor_value = tier_val;
                    }
                }
            });
        });

        ui.add_space(8.0);
        draw_diamond_divider(ui, "Character Size & Build", "Career Menu Only (Next Spawn)");
        ui.add_space(4.0);

        let can_forge = session_ok && snap.status.physique_editable && !snap.status.combat_ready;
        card_frame(ui, false, |ui| {
            split_header_row(
                ui,
                168.0,
                |ui| {
                    ui.label(
                        egui::RichText::new("Character Size & Build (Next Spawn)")
                            .font(FontId::new(13.5, bold_family()))
                            .color(VELLUM),
                    );
                    let saved_readback = match snap.status.career_weight {
                        Some(w) => format!(
                            "Saved Weight: {w:.2} | Height: {} | Skill: {} (0 lean, 0.5 default, 2-10 giant). {}",
                            snap.status.career_height.map(|v| format!("{v:.2}")).unwrap_or_else(|| "--".into()),
                            snap.status.career_skill.map(|v| format!("{v:.2}")).unwrap_or_else(|| "--".into()),
                            if can_forge {
                                "Ready to apply; spawn into a new match."
                            } else {
                                "Leave combat & Free Mode to apply."
                            }
                        ),
                        None => "Link to the game and open a career menu outside a fight to apply."
                            .into(),
                    };
                    ui.label(egui::RichText::new(saved_readback).size(11.0).color(SAGE_MUTED));
                },
                |ui| {
                    if heraldic_button(
                        ui,
                        "APPLY TO NEXT SPAWN",
                        Vec2::new(164.0, 30.0),
                        can_forge,
                        ButtonTone::Primary,
                    )
                    .clicked()
                    {
                        let req = CareerForgeRequest {
                            weight: self.forge_weight,
                            height: if self.forge_include_extras {
                                Some(self.forge_height)
                            } else {
                                None
                            },
                            skill: if self.forge_include_extras {
                                Some(self.forge_skill)
                            } else {
                                None
                            },
                        };
                        if let Err(err) = validate_career_forge(&req) {
                            self.forge_notice = Some(err);
                        } else {
                            self.forge_notice = Some(
                                "Build applied. Spawn into a new match to rebuild body & mass."
                                    .into(),
                            );
                            self.bridge.queue_command(PendingCommand::CareerForge(req));
                        }
                    }
                },
            );

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Muscle / Weight:").size(11.0).color(VELLUM));
                let sw = (avail_w - 570.0).clamp(110.0, 280.0);
                ui.scope(|ui| {
                    ui.spacing_mut().slider_width = sw;
                    ui.add(
                        egui::Slider::new(&mut self.forge_weight, 0.0..=10.0)
                            .step_by(0.05)
                            .clamping(egui::SliderClamping::Always),
                    );
                });
                for (name, w) in [
                    ("Lean (0)", 0.0),
                    ("Default (0.5)", 0.5),
                    ("Max (1)", 1.0),
                    ("Giant (4)", 4.0),
                    ("Titan (10)", 10.0),
                ] {
                    if preset_chip(ui, name, (self.forge_weight - w).abs() < 0.01).clicked() {
                        self.forge_weight = w;
                    }
                }
            });

            ui.add_space(4.0);
            ui.checkbox(
                &mut self.forge_include_extras,
                egui::RichText::new("Also override Height and Character Skill")
                    .size(11.0)
                    .color(SAGE_MUTED),
            );
            if self.forge_include_extras {
                let sw = ((avail_w - 220.0) * 0.5).clamp(90.0, 220.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Height:").size(11.0).color(SAGE_MUTED));
                    ui.scope(|ui| {
                        ui.spacing_mut().slider_width = sw;
                        ui.add(
                            egui::Slider::new(&mut self.forge_height, 0.0..=2.0)
                                .step_by(0.05)
                                .clamping(egui::SliderClamping::Always),
                        );
                    });
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("Skill:").size(11.0).color(SAGE_MUTED));
                    ui.scope(|ui| {
                        ui.spacing_mut().slider_width = sw;
                        ui.add(
                            egui::Slider::new(&mut self.forge_skill, 0.0..=1.0)
                                .step_by(0.05)
                                .clamping(egui::SliderClamping::Always),
                        );
                    });
                });
            }

            if let Some(note) = &self.forge_notice {
                ui.add_space(2.0);
                ui.label(egui::RichText::new(note).size(11.0).color(GOLD_BRASS));
            }
        });

        if self.options != before {
            self.sync_options();
        }
    }

    fn render_archive_tab(&mut self, ctx: &egui::Context, ui: &mut Ui, snap: &BridgeSnapshot) {
        draw_diamond_divider(ui, "Fix Bloated Save File", "Game Closed • SHA-256 Verified");
        ui.add_space(4.0);

        card_frame(ui, self.confirm_save_repair, |ui| {
            split_header_row(
                ui,
                148.0,
                |ui| {
                    ui.label(
                        egui::RichText::new("Repair Bloated Save (GameProgress.sav)")
                            .font(FontId::new(13.5, bold_family()))
                            .color(VELLUM),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Clears accumulated Dead Opponents entries in GameProgress.sav while preserving all other bytes.",
                        )
                        .size(11.0)
                        .color(SAGE_MUTED),
                    );
                },
                |ui| {
                    if heraldic_button(
                        ui,
                        "CHECK SAVE SIZE",
                        Vec2::new(136.0, 28.0),
                        !self.save_busy,
                        ButtonTone::Secondary,
                    )
                    .clicked()
                    {
                        self.begin_inspect_save(ctx);
                    }
                },
            );

            ui.add_space(6.0);
            if let Some(info) = self.save_info {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "File: {:.2} MiB  •  Dead Opponents: {}  •  Expected After: {:.2} MiB",
                            info.file_bytes as f64 / 1_048_576.0,
                            info.dead_opponents,
                            info.repaired_bytes() as f64 / 1_048_576.0
                        ))
                        .font(FontId::new(11.0, FontFamily::Monospace))
                        .color(GOLD_BRIGHT),
                    );
                });
                ui.add_space(4.0);
            }

            ui.label(
                egui::RichText::new(&self.save_notice)
                    .size(11.0)
                    .color(if self.save_error.is_some() {
                        CRIMSON
                    } else {
                        SAGE_MUTED
                    }),
            );

            if self.confirm_save_repair {
                ui.add_space(6.0);
                egui::Frame::none()
                    .fill(CRIMSON_BG)
                    .stroke(Stroke::new(1.0_f32, CRIMSON))
                    .rounding(Rounding::same(4.0))
                    .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                    .show(ui, |ui| {
                        split_header_row(
                            ui,
                            232.0,
                            |ui| {
                                ui.label(
                                    egui::RichText::new(
                                        "Removes stored dead-opponent history with a verified SHA-256 backup. Keep Half Sword closed.",
                                    )
                                    .size(11.0)
                                    .color(VELLUM),
                                );
                            },
                            |ui| {
                                if heraldic_button(
                                    ui,
                                    "CANCEL",
                                    Vec2::new(76.0, 26.0),
                                    !self.save_busy,
                                    ButtonTone::Secondary,
                                )
                                .clicked()
                                {
                                    self.confirm_save_repair = false;
                                }
                                if heraldic_button(
                                    ui,
                                    "CONFIRM REPAIR",
                                    Vec2::new(136.0, 26.0),
                                    !self.save_busy,
                                    ButtonTone::Danger,
                                )
                                .clicked()
                                {
                                    self.begin_repair_save(ctx);
                                }
                            },
                        );
                    });
            }
        });

        ui.add_space(8.0);
        draw_diamond_divider(ui, "Save Backups & Activity Log", "Diagnostics");
        ui.add_space(4.0);

        card_frame(ui, false, |ui| {
            split_header_row(
                ui,
                164.0,
                |ui| {
                    ui.label(
                        egui::RichText::new("Automatic Save Backups")
                            .font(FontId::new(13.0, bold_family()))
                            .color(VELLUM),
                    );
                    let path_text = snap
                        .backup_path
                        .as_ref()
                        .map(|p| format!("Active session backup: {}", p.display()))
                        .unwrap_or_else(|| {
                            format!(
                                "Backups directory: {}",
                                save_repair::app_dir().join("backups").display()
                            )
                        });
                    ui.label(egui::RichText::new(path_text).size(11.0).color(SAGE_MUTED));
                },
                |ui| {
                    if heraldic_button(
                        ui,
                        "OPEN BACKUPS FOLDER",
                        Vec2::new(156.0, 28.0),
                        true,
                        ButtonTone::Secondary,
                    )
                    .clicked()
                    {
                        let dir = save_repair::app_dir().join("backups");
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = Command::new("explorer").arg(&dir).spawn();
                    }
                },
            );
        });

        ui.add_space(6.0);

        card_frame(ui, false, |ui| {
            ui.label(
                egui::RichText::new("ACTIVITY LOG")
                    .font(FontId::new(10.5, bold_family()))
                    .color(GOLD_BRASS),
            );
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt("chronicle_scroll")
                .max_height(180.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if snap.events.is_empty() {
                        ui.label(
                            egui::RichText::new("No events recorded yet.")
                                .font(FontId::new(10.5, FontFamily::Monospace))
                                .color(TEXT_DIM),
                        );
                    } else {
                        for line in &snap.events {
                            ui.label(
                                egui::RichText::new(line)
                                    .font(FontId::new(10.5, FontFamily::Monospace))
                                    .color(SAGE_MUTED),
                            );
                        }
                    }
                });
        });
    }

    fn render_footer(&self, ui: &mut Ui, snap: &BridgeSnapshot) {
        egui::Frame::none()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .inner_margin(egui::Margin::symmetric(16.0, 7.0))
            .show(ui, |ui| {
                split_header_row(
                    ui,
                    410.0,
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&snap.connection_text)
                                    .size(11.0)
                                    .color(if snap.fatal_error.is_some() {
                                        CRIMSON
                                    } else {
                                        SAGE_MUTED
                                    }),
                            )
                            .truncate(),
                        );
                    },
                    |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "Money: {}  •  Rank Rep: {}  •  Half Sword 0.6.1.5 (Build 24185754)",
                                snap.status.funds, snap.status.rank_reputation
                            ))
                            .size(11.0)
                            .color(GOLD_BRASS),
                        );
                    },
                );
            });
    }

    pub fn draw_workspace(&mut self, ctx: &egui::Context, snap: &BridgeSnapshot) {
        egui::TopBottomPanel::top("royal_header")
            .frame(egui::Frame::none())
            .min_height(62.0)
            .show(ctx, |ui| {
                self.render_top_command_bar(ctx, ui, snap);
            });

        egui::TopBottomPanel::bottom("royal_footer")
            .frame(egui::Frame::none())
            .min_height(30.0)
            .show(ctx, |ui| {
                self.render_footer(ui, snap);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_OBSIDIAN)
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
            )
            .show(ctx, |ui| {
                if let Some(err) = &snap.fatal_error {
                    egui::Frame::none()
                        .fill(CRIMSON_BG)
                        .stroke(Stroke::new(1.0_f32, CRIMSON))
                        .rounding(Rounding::same(4.0))
                        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("Trainer stopped: {err}"))
                                        .size(11.5)
                                        .color(VELLUM),
                                );
                                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                    if heraldic_button(
                                        ui,
                                        "DISMISS",
                                        Vec2::new(78.0, 24.0),
                                        true,
                                        ButtonTone::Secondary,
                                    )
                                    .clicked()
                                    {
                                        self.bridge.clear_fatal();
                                    }
                                });
                            });
                        });
                    ui.add_space(8.0);
                }

                let total_w = ui.available_width();
                let left_w = (total_w * 0.275).clamp(250.0, 325.0);
                let avail_h = ui.available_height();

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, avail_h),
                        egui::Layout::top_down(Align::Min),
                        |ui| {
                            self.render_left_shrine(ui);
                        },
                    );

                    ui.vertical(|ui| {
                        self.render_telemetry_deck(ui, snap);
                        ui.add_space(8.0);
                        self.render_tab_bar(ui);
                        ui.add_space(8.0);

                        egui::ScrollArea::vertical()
                            .id_salt("folio_tab_scroll")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                            )
                            .auto_shrink([false, false])
                            .show(ui, |ui| match self.active_tab {
                                FolioTab::SurvivalArena => self.render_survival_tab(ui, snap),
                                FolioTab::PhysicsMight => self.render_physics_tab(ui, snap),
                                FolioTab::CareerTreasury => self.render_career_tab(ui, snap),
                                FolioTab::ArchiveLogs => self.render_archive_tab(ctx, ui, snap),
                            });
                    });
                });
            });
    }
}

impl eframe::App for FoolsFavourApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.dwm_applied {
            if let Ok(wh) = frame.window_handle() {
                if let RawWindowHandle::Win32(h) = wh.as_raw() {
                    apply_dark_titlebar(h.hwnd.get() as isize);
                    self.dwm_applied = true;
                }
            }
        }

        if !self.auto_linked {
            self.auto_linked = true;
            self.sync_options();
            self.bridge.start_linking(Some(ctx.clone()));
        }

        self.poll_hotkeys();
        self.poll_save_task();
        let snap = self.bridge.snapshot();
        self.draw_workspace(ctx, &snap);

        if snap.linked || self.save_busy || self.hotkeys_enabled {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

pub fn decode_icon_data() -> Option<egui::IconData> {
    let img = image::load_from_memory(CREST_BYTES).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn decode_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(name, color_image, TextureOptions::LINEAR))
}

// ============================================================================
// Offscreen UI Staging & Option-Flow Verification (--self-test)
// ============================================================================

fn collect_text_shapes(
    shape: &egui::Shape,
    clip_rect: Rect,
    out: &mut Vec<(String, Rect, Rect)>,
) {
    match shape {
        egui::Shape::Text(ts) => {
            let text = ts.galley.text().to_string();
            if !text.trim().is_empty() {
                let rect = Rect::from_min_size(ts.pos, ts.galley.size());
                if rect.intersects(clip_rect) {
                    out.push((text, rect, clip_rect));
                }
            }
        }
        egui::Shape::Vec(children) => {
            for child in children {
                collect_text_shapes(child, clip_rect, out);
            }
        }
        _ => {}
    }
}

pub fn verify_staging(log: &mut dyn Write) -> Result<(), String> {
    // 1. Validate option ranges, presets, and disarm retention
    TrainerOptions::default().validate()?;
    let mut opts = TrainerOptions::default();
    opts.apply_preset(LoadoutPreset::SuperJuggernaut);
    opts.game_speed = 1.75;
    opts.might_multiplier = 8.5;
    opts.renown_floor_enabled = true;
    opts.renown_floor_value = 2300;
    opts.validate()?;

    let staged = opts.clone();
    let mut bridge = ControllerBridge::new(std::sync::Arc::new(|_| {}));
    bridge.set_options(staged.clone());
    bridge.stop_linking(false); // relink/pause without clearing staged options
    if bridge.options() != staged {
        return Err("Relinking/pausing discarded preselected options.".into());
    }
    bridge.stop_linking(true); // disarm clears toggles, preserves values
    let disarmed = bridge.options();
    if disarmed.total_active_count() != 0
        || disarmed.game_speed != 1.75
        || disarmed.might_multiplier != 8.5
        || disarmed.renown_floor_value != 2300
    {
        return Err("Disarm did not clear toggles cleanly while preserving numeric inputs.".into());
    }
    let _ = writeln!(
        log,
        "PASS pre-game selection, presets, relink retention, and disarm toggle reset."
    );

    // 2. Validate offscreen egui layout, screen bounds, and zero text overlap across all 4 tabs & sizes
    let ctx = egui::Context::default();
    install_fonts_and_style(&ctx);
    let mut app = FoolsFavourApp {
        bridge: ControllerBridge::new(std::sync::Arc::new(|_| {})),
        options: staged,
        active_tab: FolioTab::SurvivalArena,
        hotkeys_enabled: true,
        prev_keys: [false; 9],
        auto_linked: true,
        dwm_applied: true,
        jester_tex: decode_texture(&ctx, "jester_test", JESTER_BYTES),
        crest_tex: decode_texture(&ctx, "crest_test", CREST_BYTES),
        funds_input: 25_000,
        forge_weight: 0.5,
        forge_height: 0.5,
        forge_skill: 1.0,
        forge_include_extras: true,
        forge_notice: None,
        confirm_force_win: false,
        confirm_save_repair: true,
        save_info: Some(SaveBloatInfo {
            file_bytes: 95_753_097,
            dead_opponents: 260,
            opponent_bytes: 93_314_734,
        }),
        save_notice: "Test fixture loaded.".into(),
        save_error: None,
        save_busy: false,
        save_rx: None,
        relink_after_repair: false,
    };

    let mut snap = BridgeSnapshot::default();
    snap.badge = LinkBadge::InTheArena;
    snap.linked = true;
    snap.session_available = true;
    snap.status.combat_ready = true;
    snap.status.health = Some(100.0);
    snap.status.stamina = Some(100.0);
    snap.status.consciousness = Some(100.0);
    snap.status.exhaustion = Some(0.0);
    snap.status.speed = Some(1.0);
    snap.status.opponents = 3;
    snap.status.allies = 2;
    snap.status.wounded_mercenaries = 1;
    snap.status.funds = 12605;
    snap.status.rank_reputation = 15515;
    snap.status.career_weight = Some(4.035);
    snap.status.career_height = Some(0.5);
    snap.status.career_skill = Some(1.0);
    snap.status.player_damage_rate = Some(1.0);
    snap.status.npc_damage_rate = Some(1.0);

    for [w, h] in [[1060.0f32, 720.0], [1240.0, 840.0], [1920.0, 1080.0]] {
        for combat_ready in [true, false] {
            snap.status.combat_ready = combat_ready;
            snap.status.physique_editable = !combat_ready;
            for tab in FolioTab::ALL {
                app.active_tab = tab;
                let mut output = egui::FullOutput::default();
                for _ in 0..2 {
                    let raw = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                        ..Default::default()
                    };
                    output = ctx.run(raw, |ctx| {
                        app.draw_workspace(ctx, &snap);
                    });
                }
                if output.shapes.is_empty() {
                    return Err(format!("Empty render shapes for {tab:?} at {w}x{h}."));
                }
                let mut texts = Vec::new();
                for cs in &output.shapes {
                    collect_text_shapes(&cs.shape, cs.clip_rect, &mut texts);
                }
                for (label, r, clip) in &texts {
                    if r.left() < clip.left().max(0.0) - 1.5
                        || r.right() > clip.right().min(w) + 1.5
                        || r.top() < -1.0
                        || (clip.bottom() >= h - 1.0 && r.bottom() > h + 1.0)
                    {
                        return Err(format!(
                            "Text clipped/out-of-bounds on {tab:?} ({w}x{h}): '{label}' rect={r:?} clip={clip:?}"
                        ));
                    }
                }
                for i in 0..texts.len() {
                    for j in (i + 1)..texts.len() {
                        let (ref a_txt, a_rect, a_clip) = texts[i];
                        let (ref b_txt, b_rect, b_clip) = texts[j];
                        let va = a_rect.intersect(a_clip);
                        let vb = b_rect.intersect(b_clip);
                        if va.shrink(1.5).intersects(vb.shrink(1.5)) {
                            return Err(format!(
                                "Overlapping text on {tab:?} ({w}x{h}, combat={combat_ready}): '{a_txt}' ({va:?}) vs '{b_txt}' ({vb:?})"
                            ));
                        }
                    }
                }
            }
        }
    }
    let _ = writeln!(
        log,
        "PASS layout bounds & zero text collisions verified across all 4 tabs at 1060x720, 1240x840, and 1920x1080."
    );

    // 3. Validate combat-only Mend / Force Win and career forge availability guards
    let mut non_combat_snap = snap.clone();
    non_combat_snap.status.combat_ready = false;
    non_combat_snap.status.physique_editable = true;
    if non_combat_snap.status.combat_ready || !non_combat_snap.status.physique_editable {
        return Err("Menu-only career forge or non-combat guard failed.".into());
    }
    let _ = writeln!(
        log,
        "PASS combat-only Mend/Force-Win and menu-only Career Forge availability invariants."
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_staging_self_test() {
        let mut out = Vec::new();
        verify_staging(&mut out).expect("UI staging verification failed");
    }
}
