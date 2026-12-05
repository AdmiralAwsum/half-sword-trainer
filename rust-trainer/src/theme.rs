use eframe::egui::{
    self, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Mesh, Painter,
    Pos2, Rect, Response, Rounding, Sense, Shape, Stroke, Ui, Vec2,
};
use std::fs;
use std::path::Path;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

// ============================================================================
// Royal Folio Color Palette
// ============================================================================

pub const BG_OBSIDIAN: Color32 = Color32::from_rgb(14, 17, 15);
pub const BG_PANEL: Color32 = Color32::from_rgb(21, 25, 21);
pub const SURFACE_CARD: Color32 = Color32::from_rgb(27, 32, 26);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(35, 42, 33);
pub const SURFACE_ACTIVE: Color32 = Color32::from_rgb(35, 45, 30);
pub const SURFACE_DEEP: Color32 = Color32::from_rgb(17, 20, 18);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(59, 60, 45);
pub const BORDER_ACTIVE: Color32 = Color32::from_rgb(109, 127, 73);
pub const BORDER_DIM: Color32 = Color32::from_rgb(44, 46, 36);

pub const GOLD_BRASS: Color32 = Color32::from_rgb(202, 172, 105);
pub const GOLD_BRIGHT: Color32 = Color32::from_rgb(226, 197, 132);
pub const GOLD_DIM: Color32 = Color32::from_rgb(118, 105, 64);

pub const VELLUM: Color32 = Color32::from_rgb(236, 229, 211);
pub const SAGE_MUTED: Color32 = Color32::from_rgb(151, 157, 137);
pub const TEXT_DIM: Color32 = Color32::from_rgb(108, 112, 97);

pub const GREEN_VITAL: Color32 = Color32::from_rgb(151, 185, 113);
pub const GREEN_TRACK: Color32 = Color32::from_rgb(122, 145, 78);
pub const CRIMSON: Color32 = Color32::from_rgb(194, 115, 98);
pub const CRIMSON_BG: Color32 = Color32::from_rgb(59, 36, 32);
pub const CRIMSON_HOVER: Color32 = Color32::from_rgb(83, 48, 42);
pub const TRACK_DARK: Color32 = Color32::from_rgb(48, 52, 42);

pub fn serif_family() -> FontFamily {
    FontFamily::Name("RoyalSerif".into())
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("RoyalBold".into())
}

pub fn install_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let load_font = |name: &str, path: &str, fonts: &mut FontDefinitions| -> bool {
        if let Ok(bytes) = fs::read(Path::new(path)) {
            fonts
                .font_data
                .insert(name.to_string(), FontData::from_owned(bytes).into());
            true
        } else {
            false
        }
    };

    let has_palatino = load_font("palatino", r"C:\Windows\Fonts\pala.ttf", &mut fonts)
        || load_font("palatino", r"C:\Windows\Fonts\georgia.ttf", &mut fonts);
    let has_segoe = load_font("segoe", r"C:\Windows\Fonts\segoeui.ttf", &mut fonts);
    let has_segoe_bold = load_font("segoe_bold", r"C:\Windows\Fonts\segoeuib.ttf", &mut fonts);
    let has_consolas = load_font("consolas", r"C:\Windows\Fonts\consola.ttf", &mut fonts);

    if has_segoe {
        if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
            prop.insert(0, "segoe".to_string());
        }
    }
    if has_consolas {
        if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
            mono.insert(0, "consolas".to_string());
        }
    }

    let mut serif_list = Vec::new();
    if has_palatino {
        serif_list.push("palatino".to_string());
    }
    if has_segoe {
        serif_list.push("segoe".to_string());
    }
    if let Some(default_prop) = fonts.families.get(&FontFamily::Proportional) {
        serif_list.extend(default_prop.iter().cloned());
    }
    fonts.families.insert(serif_family(), serif_list);

    let mut bold_list = Vec::new();
    if has_segoe_bold {
        bold_list.push("segoe_bold".to_string());
    } else if has_segoe {
        bold_list.push("segoe".to_string());
    }
    if let Some(default_prop) = fonts.families.get(&FontFamily::Proportional) {
        bold_list.extend(default_prop.iter().cloned());
    }
    fonts.families.insert(bold_family(), bold_list);

    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = BG_OBSIDIAN;
    style.visuals.window_fill = BG_PANEL;
    style.visuals.extreme_bg_color = SURFACE_DEEP;
    style.visuals.faint_bg_color = SURFACE_CARD;
    style.visuals.override_text_color = Some(VELLUM);
    style.visuals.selection.bg_fill = Color32::from_rgb(76, 88, 52);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, GOLD_BRASS);

    style.visuals.widgets.noninteractive.bg_fill = SURFACE_CARD;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, SAGE_MUTED);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    style.visuals.widgets.inactive.bg_fill = SURFACE_CARD;
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, VELLUM);
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    style.visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, GOLD_BRIGHT);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, GOLD_DIM);
    style.visuals.widgets.active.bg_fill = SURFACE_ACTIVE;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, GOLD_BRIGHT);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, GOLD_BRASS);

    style.visuals.slider_trailing_fill = true;
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.scroll.bar_width = 7.0;
    ctx.set_style(style);
}

pub fn apply_dark_titlebar(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            20,
            &dark as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        // COLORREF is 0x00BBGGRR matching BG_OBSIDIAN (14, 17, 15)
        let caption: u32 = ((BG_OBSIDIAN.b() as u32) << 16)
            | ((BG_OBSIDIAN.g() as u32) << 8)
            | (BG_OBSIDIAN.r() as u32);
        let _ = DwmSetWindowAttribute(
            hwnd,
            35,
            &caption as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

// ============================================================================
// Custom Royal Folio Painters & Widgets
// ============================================================================

pub fn draw_corner_filigree(painter: &Painter, rect: Rect, color: Color32, arm: f32) {
    let stroke = Stroke::new(1.5_f32, color);
    let r = rect.shrink(1.0);
    // Top-left
    painter.line_segment([r.left_top(), Pos2::new(r.left() + arm, r.top())], stroke);
    painter.line_segment([r.left_top(), Pos2::new(r.left(), r.top() + arm)], stroke);
    // Top-right
    painter.line_segment([r.right_top(), Pos2::new(r.right() - arm, r.top())], stroke);
    painter.line_segment([r.right_top(), Pos2::new(r.right(), r.top() + arm)], stroke);
    // Bottom-left
    painter.line_segment([r.left_bottom(), Pos2::new(r.left() + arm, r.bottom())], stroke);
    painter.line_segment([r.left_bottom(), Pos2::new(r.left(), r.bottom() - arm)], stroke);
    // Bottom-right
    painter.line_segment([r.right_bottom(), Pos2::new(r.right() - arm, r.bottom())], stroke);
    painter.line_segment([r.right_bottom(), Pos2::new(r.right(), r.bottom() - arm)], stroke);
}

pub fn draw_vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    painter.add(Shape::mesh(mesh));
}

pub fn draw_diamond_divider(ui: &mut Ui, title: &str, subtitle: &str) {
    let avail = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail, 24.0), Sense::hover());
    let painter = ui.painter();

    let title_galley = painter.layout_no_wrap(
        title.to_uppercase(),
        FontId::new(11.0, bold_family()),
        GOLD_BRASS,
    );
    let title_pos = Pos2::new(rect.left(), rect.center().y - title_galley.size().y / 2.0);
    painter.galley(title_pos, title_galley.clone(), GOLD_BRASS);

    let sub_galley = painter.layout_no_wrap(
        subtitle.to_uppercase(),
        FontId::new(9.5, FontFamily::Proportional),
        SAGE_MUTED,
    );
    let sub_pos = Pos2::new(
        rect.right() - sub_galley.size().x,
        rect.center().y - sub_galley.size().y / 2.0,
    );
    painter.galley(sub_pos, sub_galley.clone(), SAGE_MUTED);

    let line_left = title_pos.x + title_galley.size().x + 10.0;
    let line_right = sub_pos.x - 10.0;
    if line_right - line_left > 24.0 {
        let mid_x = (line_left + line_right) * 0.5;
        let y = rect.center().y;
        painter.line_segment(
            [Pos2::new(line_left, y), Pos2::new(mid_x - 6.0, y)],
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );
        painter.line_segment(
            [Pos2::new(mid_x + 6.0, y), Pos2::new(line_right, y)],
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );
        let d = 3.5;
        painter.add(Shape::convex_polygon(
            vec![
                Pos2::new(mid_x, y - d),
                Pos2::new(mid_x + d, y),
                Pos2::new(mid_x, y + d),
                Pos2::new(mid_x - d, y),
            ],
            GOLD_DIM,
            Stroke::NONE,
        ));
    }
}

#[derive(Clone, Copy)]
pub enum ButtonTone {
    Primary,
    Secondary,
    Danger,
}

pub fn heraldic_button_at(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    enabled: bool,
    tone: ButtonTone,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let id = ui.make_persistent_id(egui::Id::new(("heraldic_btn", label, rect.min.x as i32, rect.min.y as i32)));
    let response = ui.interact(rect, id, sense);
    if response.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let hovered = enabled && response.hovered();
    let (bg, border, text_col) = match tone {
        ButtonTone::Primary => {
            if !enabled {
                (SURFACE_CARD, BORDER_DIM, TEXT_DIM)
            } else if hovered {
                (GOLD_BRIGHT, GOLD_BRIGHT, BG_OBSIDIAN)
            } else {
                (GOLD_BRASS, GOLD_BRASS, BG_OBSIDIAN)
            }
        }
        ButtonTone::Danger => {
            if !enabled {
                (SURFACE_CARD, BORDER_DIM, TEXT_DIM)
            } else if hovered {
                (CRIMSON_HOVER, CRIMSON, VELLUM)
            } else {
                (CRIMSON_BG, CRIMSON, VELLUM)
            }
        }
        ButtonTone::Secondary => {
            if !enabled {
                (SURFACE_CARD, BORDER_DIM, TEXT_DIM)
            } else if hovered {
                (SURFACE_HOVER, GOLD_DIM, GOLD_BRIGHT)
            } else {
                (SURFACE_CARD, BORDER_SUBTLE, VELLUM)
            }
        }
    };

    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(3.0), bg);
    painter.rect_stroke(rect, Rounding::same(3.0), Stroke::new(1.0_f32, border));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(11.0, bold_family()),
        text_col,
    );

    response
}

pub fn heraldic_button(
    ui: &mut Ui,
    label: &str,
    size: Vec2,
    enabled: bool,
    tone: ButtonTone,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    heraldic_button_at(ui, rect, label, enabled, tone)
}

pub fn draw_pill_switch(painter: &Painter, track: Rect, checked: bool, enabled: bool) {
    let radius = track.height() * 0.5;
    let track_col = if !enabled {
        Color32::from_rgb(42, 44, 38)
    } else if checked {
        GREEN_TRACK
    } else {
        Color32::from_rgb(66, 70, 58)
    };
    painter.rect_filled(track, Rounding::same(radius), track_col);
    painter.rect_stroke(
        track,
        Rounding::same(radius),
        Stroke::new(
            1.0_f32,
            if checked && enabled {
                BORDER_ACTIVE
            } else {
                Color32::from_rgb(94, 96, 76)
            },
        ),
    );

    let knob_r = (track.height() - 6.0) * 0.5;
    let cx = if checked {
        track.right() - knob_r - 3.5
    } else {
        track.left() + knob_r + 3.5
    };
    let knob_col = if !enabled {
        Color32::from_rgb(90, 93, 82)
    } else if checked {
        VELLUM
    } else {
        Color32::from_rgb(186, 190, 170)
    };
    painter.circle_filled(Pos2::new(cx, track.center().y), knob_r, knob_col);
}

pub fn folio_toggle_card(
    ui: &mut Ui,
    title: &str,
    description: &str,
    hotkey: Option<&str>,
    checked: &mut bool,
    width: f32,
) -> Response {
    let height = 66.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.clicked() {
        *checked = !*checked;
    }

    let hovered = response.hovered();
    let fill = if *checked {
        SURFACE_ACTIVE
    } else if hovered {
        SURFACE_HOVER
    } else {
        SURFACE_CARD
    };
    let border = if *checked {
        BORDER_ACTIVE
    } else if hovered {
        GOLD_DIM
    } else {
        BORDER_SUBTLE
    };

    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(4.0), fill);
    painter.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, border));
    if *checked {
        let stripe = Rect::from_min_max(
            Pos2::new(rect.left() + 1.0, rect.top() + 10.0),
            Pos2::new(rect.left() + 4.0, rect.bottom() - 10.0),
        );
        painter.rect_filled(stripe, Rounding::same(1.0), GOLD_BRASS);
    }

    let switch_w = 38.0;
    let switch_h = 20.0;
    let switch_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 14.0 - switch_w * 0.5, rect.center().y),
        Vec2::new(switch_w, switch_h),
    );
    draw_pill_switch(painter, switch_rect, *checked, true);

    let text_left = rect.left() + 14.0;
    let text_right = switch_rect.left() - 10.0;
    let avail_w = (text_right - text_left).max(40.0);

    let hk_layout = hotkey.map(|hk| {
        let g = painter.layout_no_wrap(
            hk.to_string(),
            FontId::new(9.5, FontFamily::Monospace),
            if *checked { GOLD_BRIGHT } else { GOLD_BRASS },
        );
        let pad_x = 5.0;
        let badge_w = g.size().x + pad_x * 2.0;
        (g, pad_x, badge_w)
    });
    let reserved_hk = hk_layout
        .as_ref()
        .map(|(_, _, bw)| bw + 8.0)
        .unwrap_or(0.0);
    let title_max_w = (avail_w - reserved_hk).max(30.0);

    let title_galley = painter.layout(
        title.to_string(),
        FontId::new(13.0, bold_family()),
        if *checked { GOLD_BRIGHT } else { VELLUM },
        title_max_w,
    );
    let title_pos = Pos2::new(text_left, rect.top() + 10.0);
    painter.galley(title_pos, title_galley.clone(), VELLUM);

    if let Some((hk_galley, pad_x, badge_w)) = hk_layout {
        let badge_h = 16.0;
        let badge_x = (title_pos.x + title_galley.size().x + 8.0).min(text_right - badge_w);
        if badge_x > title_pos.x + 12.0 {
            let badge_rect = Rect::from_min_size(
                Pos2::new(badge_x, title_pos.y + 1.0),
                Vec2::new(badge_w, badge_h),
            );
            painter.rect_filled(badge_rect, Rounding::same(3.0), SURFACE_DEEP);
            painter.rect_stroke(
                badge_rect,
                Rounding::same(3.0),
                Stroke::new(1.0_f32, if *checked { GOLD_DIM } else { BORDER_SUBTLE }),
            );
            painter.galley(
                Pos2::new(badge_rect.left() + pad_x, badge_rect.top() + 2.0),
                hk_galley,
                GOLD_BRASS,
            );
        }
    }

    let desc_galley = painter.layout(
        description.to_string(),
        FontId::new(11.0, FontFamily::Proportional),
        SAGE_MUTED,
        avail_w,
    );
    painter.galley(Pos2::new(text_left, rect.top() + 30.0), desc_galley, SAGE_MUTED);

    response
}

pub fn preset_chip(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let font = FontId::new(10.5, bold_family());
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), VELLUM);
    let size = Vec2::new(galley.size().x + 16.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let fill = if selected {
        SURFACE_ACTIVE
    } else if response.hovered() {
        SURFACE_HOVER
    } else {
        SURFACE_DEEP
    };
    let border = if selected {
        GOLD_BRASS
    } else if response.hovered() {
        GOLD_DIM
    } else {
        BORDER_SUBTLE
    };
    let text_col = if selected {
        GOLD_BRIGHT
    } else if response.hovered() {
        VELLUM
    } else {
        SAGE_MUTED
    };

    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(3.0), fill);
    painter.rect_stroke(rect, Rounding::same(3.0), Stroke::new(1.0_f32, border));
    painter.text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    response
}

pub fn vital_gauge_card(
    ui: &mut Ui,
    title: &str,
    value: Option<f64>,
    subline: &str,
    accent: Color32,
    width: f32,
) {
    let height = 98.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, Rounding::same(4.0), SURFACE_CARD);
    painter.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, BORDER_SUBTLE));
    draw_corner_filigree(painter, rect, BORDER_DIM, 6.0);

    painter.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        title.to_uppercase(),
        FontId::new(10.0, bold_family()),
        SAGE_MUTED,
    );

    let readout = match value {
        Some(v) => format!("{v:.1}"),
        None => "--".to_string(),
    };
    painter.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 28.0),
        Align2::LEFT_TOP,
        readout,
        FontId::new(28.0, serif_family()),
        if value.is_some() { VELLUM } else { TEXT_DIM },
    );

    painter.text(
        Pos2::new(rect.right() - 12.0, rect.top() + 10.0),
        Align2::RIGHT_TOP,
        subline,
        FontId::new(9.5, FontFamily::Proportional),
        TEXT_DIM,
    );

    // 10-segment gilded telemetry bar
    let bar_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 12.0, rect.bottom() - 15.0),
        Pos2::new(rect.right() - 12.0, rect.bottom() - 9.0),
    );
    let segments = 10;
    let gap = 3.0;
    let seg_w = ((bar_rect.width() - gap * (segments - 1) as f32) / segments as f32).max(2.0);
    let ratio = value.map(|v| (v / 100.0).clamp(0.0, 1.0)).unwrap_or(0.0);
    let filled_exact = ratio * segments as f64;

    for i in 0..segments {
        let x0 = bar_rect.left() + i as f32 * (seg_w + gap);
        let seg = Rect::from_min_size(Pos2::new(x0, bar_rect.top()), Vec2::new(seg_w, bar_rect.height()));
        painter.rect_filled(seg, Rounding::same(1.0), TRACK_DARK);
        if value.is_some() {
            let frac = (filled_exact - i as f64).clamp(0.0, 1.0) as f32;
            if frac > 0.01 {
                let active_seg = Rect::from_min_size(
                    seg.min,
                    Vec2::new(seg.width() * frac, seg.height()),
                );
                painter.rect_filled(active_seg, Rounding::same(1.0), accent);
            }
        }
    }
}

pub fn card_frame(ui: &mut Ui, active: bool, add_contents: impl FnOnce(&mut Ui)) {
    egui::Frame::none()
        .fill(if active { SURFACE_ACTIVE } else { SURFACE_CARD })
        .stroke(Stroke::new(
            1.0_f32,
            if active { BORDER_ACTIVE } else { BORDER_SUBTLE },
        ))
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
}

pub fn split_header_row(
    ui: &mut Ui,
    right_width: f32,
    left: impl FnOnce(&mut Ui),
    right: impl FnOnce(&mut Ui),
) {
    let total_w = ui.available_width();
    let gap = 12.0;
    let left_w = (total_w - right_width - gap).max(100.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, 0.0),
            egui::Layout::top_down(Align::Min),
            |ui| {
                ui.set_max_width(left_w);
                left(ui);
            },
        );
        ui.allocate_ui_with_layout(
            Vec2::new(right_width, 0.0),
            egui::Layout::right_to_left(Align::Center),
            |ui| {
                right(ui);
            },
        );
    });
}

pub fn toggle_header_row(
    ui: &mut Ui,
    title: &str,
    description: &str,
    hotkey: Option<&str>,
    checked: &mut bool,
    readout: Option<&str>,
) {
    let is_checked = *checked;
    split_header_row(
        ui,
        52.0,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(FontId::new(13.5, bold_family()))
                        .color(if is_checked { GOLD_BRIGHT } else { VELLUM }),
                );
                if let Some(hk) = hotkey {
                    egui::Frame::none()
                        .fill(SURFACE_DEEP)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .rounding(Rounding::same(3.0))
                        .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(hk)
                                    .font(FontId::new(9.5, FontFamily::Monospace))
                                    .color(GOLD_BRASS),
                            );
                        });
                }
                if let Some(val) = readout {
                    egui::Frame::none()
                        .fill(SURFACE_DEEP)
                        .stroke(Stroke::new(1.0_f32, if is_checked { GOLD_DIM } else { BORDER_DIM }))
                        .rounding(Rounding::same(3.0))
                        .inner_margin(egui::Margin::symmetric(6.0, 1.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(val)
                                    .font(FontId::new(10.5, FontFamily::Monospace))
                                    .color(if is_checked { GOLD_BRIGHT } else { SAGE_MUTED }),
                            );
                        });
                }
            });
            ui.label(
                egui::RichText::new(description)
                    .size(11.0)
                    .color(SAGE_MUTED),
            );
        },
        |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                *checked = !*checked;
            }
            draw_pill_switch(ui.painter(), rect, *checked, true);
        },
    );
}
