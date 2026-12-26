use eframe::egui;

pub struct Palette {
    pub bg_canvas: egui::Color32,
    pub bg_panel: egui::Color32,
    pub bg_card: egui::Color32,
    pub bg_card_hover: egui::Color32,
    pub border: egui::Color32,
    pub text_primary: egui::Color32,
    pub text_secondary: egui::Color32,
    pub accent: egui::Color32,
    pub accent_soft: egui::Color32,
}

pub fn get_palette(theme_idx: usize, accent_idx: usize) -> Palette {
    let accent = match accent_idx {
        1 => egui::Color32::from_rgb(16, 185, 129),
        2 => egui::Color32::from_rgb(139, 92, 246),
        3 => egui::Color32::from_rgb(245, 158, 11),
        4 => egui::Color32::from_rgb(244, 63, 94),
        5 => egui::Color32::from_rgb(236, 72, 153),
        6 => egui::Color32::from_rgb(148, 163, 184),
        _ => egui::Color32::from_rgb(56, 189, 248),
    };
    let accent_soft = egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 30);
    match theme_idx {
        1 => Palette {
            bg_canvas: egui::Color32::from_rgb(14, 14, 17),
            bg_panel: egui::Color32::from_rgb(21, 21, 26),
            bg_card: egui::Color32::from_rgb(27, 27, 34),
            bg_card_hover: egui::Color32::from_rgb(37, 37, 46),
            border: egui::Color32::from_rgb(48, 48, 60),
            text_primary: egui::Color32::from_rgb(246, 246, 250),
            text_secondary: egui::Color32::from_rgb(154, 154, 168),
            accent,
            accent_soft,
        },
        2 => Palette {
            bg_canvas: egui::Color32::from_rgb(6, 11, 24),
            bg_panel: egui::Color32::from_rgb(10, 18, 38),
            bg_card: egui::Color32::from_rgb(15, 26, 51),
            bg_card_hover: egui::Color32::from_rgb(22, 37, 68),
            border: egui::Color32::from_rgb(31, 53, 96),
            text_primary: egui::Color32::from_rgb(234, 242, 255),
            text_secondary: egui::Color32::from_rgb(143, 168, 204),
            accent,
            accent_soft,
        },
        3 => Palette {
            bg_canvas: egui::Color32::from_rgb(6, 16, 11),
            bg_panel: egui::Color32::from_rgb(10, 24, 17),
            bg_card: egui::Color32::from_rgb(15, 34, 24),
            bg_card_hover: egui::Color32::from_rgb(22, 49, 36),
            border: egui::Color32::from_rgb(30, 68, 51),
            text_primary: egui::Color32::from_rgb(238, 251, 243),
            text_secondary: egui::Color32::from_rgb(135, 177, 155),
            accent,
            accent_soft,
        },
        4 => Palette {
            bg_canvas: egui::Color32::from_rgb(13, 8, 24),
            bg_panel: egui::Color32::from_rgb(20, 13, 36),
            bg_card: egui::Color32::from_rgb(28, 18, 51),
            bg_card_hover: egui::Color32::from_rgb(40, 26, 71),
            border: egui::Color32::from_rgb(58, 40, 97),
            text_primary: egui::Color32::from_rgb(245, 238, 255),
            text_secondary: egui::Color32::from_rgb(178, 155, 209),
            accent,
            accent_soft,
        },
        5 => Palette {
            bg_canvas: egui::Color32::from_rgb(243, 245, 249),
            bg_panel: egui::Color32::from_rgb(255, 255, 255),
            bg_card: egui::Color32::from_rgb(255, 255, 255),
            bg_card_hover: egui::Color32::from_rgb(238, 242, 248),
            border: egui::Color32::from_rgb(220, 227, 238),
            text_primary: egui::Color32::from_rgb(17, 24, 39),
            text_secondary: egui::Color32::from_rgb(100, 116, 139),
            accent,
            accent_soft,
        },
        _ => Palette {
            bg_canvas: egui::Color32::from_rgb(9, 11, 16),
            bg_panel: egui::Color32::from_rgb(14, 17, 24),
            bg_card: egui::Color32::from_rgb(20, 25, 35),
            bg_card_hover: egui::Color32::from_rgb(28, 35, 48),
            border: egui::Color32::from_rgb(35, 44, 61),
            text_primary: egui::Color32::from_rgb(244, 247, 251),
            text_secondary: egui::Color32::from_rgb(139, 150, 168),
            accent,
            accent_soft,
        },
    }
}

pub fn readable_on(color: egui::Color32) -> egui::Color32 {
    let lum = 0.299 * color.r() as f32 + 0.587 * color.g() as f32 + 0.114 * color.b() as f32;
    if lum > 165.0 {
        egui::Color32::from_rgb(10, 14, 22)
    } else {
        egui::Color32::WHITE
    }
}

pub fn apply_modern_theme(
    ctx: &egui::Context,
    theme_idx: usize,
    accent_idx: usize,
    font_size: f32,
    rounding: f32,
    compact: bool,
) -> Palette {
    let pal = get_palette(theme_idx, accent_idx);
    let is_light = theme_idx == 5;
    let mut visuals = if is_light { egui::Visuals::light() } else { egui::Visuals::dark() };
    visuals.dark_mode = !is_light;
    visuals.panel_fill = pal.bg_canvas;
    visuals.window_fill = pal.bg_panel;
    visuals.extreme_bg_color = pal.bg_card;
    visuals.faint_bg_color = pal.bg_card;
    visuals.override_text_color = Some(pal.text_primary);
    visuals.hyperlink_color = pal.accent;
    visuals.slider_trailing_fill = true;
    visuals.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 110);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.noninteractive.bg_fill = pal.bg_card;
    visuals.widgets.noninteractive.weak_bg_fill = pal.bg_card;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, pal.border);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.noninteractive.rounding = egui::Rounding::same(rounding);
    visuals.widgets.inactive.bg_fill = pal.bg_card;
    visuals.widgets.inactive.weak_bg_fill = pal.bg_card;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, pal.border);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.inactive.rounding = egui::Rounding::same(rounding);
    visuals.widgets.hovered.bg_fill = pal.bg_card_hover;
    visuals.widgets.hovered.weak_bg_fill = pal.bg_card_hover;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.2_f32, pal.accent);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.5_f32, pal.text_primary);
    visuals.widgets.hovered.rounding = egui::Rounding::same(rounding);
    visuals.widgets.active.bg_fill = pal.accent;
    visuals.widgets.active.weak_bg_fill = pal.accent;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.5_f32, pal.accent);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.5_f32, readable_on(pal.accent));
    visuals.widgets.active.rounding = egui::Rounding::same(rounding);
    visuals.widgets.open.bg_fill = pal.bg_card_hover;
    visuals.widgets.open.weak_bg_fill = pal.bg_card_hover;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, pal.text_primary);
    visuals.window_rounding = egui::Rounding::same(rounding + 6.0);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, pal.border);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 8.0),
        blur: 28.0,
        spread: 0.0,
        color: egui::Color32::from_black_alpha(if is_light { 30 } else { 110 }),
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 18.0,
        spread: 0.0,
        color: egui::Color32::from_black_alpha(if is_light { 25 } else { 90 }),
    };
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::new(font_size, egui::FontFamily::Proportional));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::new(font_size, egui::FontFamily::Proportional));
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::new(font_size + 6.0, egui::FontFamily::Proportional));
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::new((font_size - 1.5).max(10.0), egui::FontFamily::Proportional));
    if compact {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(9.0, 5.0);
    } else {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(11.0, 6.0);
    }
    style.spacing.window_margin = egui::Margin::same(16.0);
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    style.animation_time = 0.09;
    style.interaction.selectable_labels = false;
    ctx.set_style(style);
    pal
}

pub fn card<R>(
    ui: &mut egui::Ui,
    pal: &Palette,
    rounding: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let shadow_alpha = if ui.visuals().dark_mode { 55 } else { 18 };
    egui::Frame::none()
        .fill(pal.bg_card)
        .stroke(egui::Stroke::new(1.0_f32, pal.border))
        .rounding(egui::Rounding::same(rounding + 4.0))
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .shadow(egui::epaint::Shadow {
            offset: egui::vec2(0.0, 3.0),
            blur: 12.0,
            spread: 0.0,
            color: egui::Color32::from_black_alpha(shadow_alpha),
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui)
        })
}

pub fn section_header(ui: &mut egui::Ui, pal: &Palette, icon: &str, title: &str) {
    ui.horizontal(|ui| {
        let (bar, _) = ui.allocate_exact_size(egui::vec2(3.0, 18.0), egui::Sense::hover());
        ui.painter().rect_filled(bar, egui::Rounding::same(1.5), pal.accent);
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(format!("{}  {}", icon, title))
                .strong()
                .size(15.0)
                .color(pal.text_primary),
        );
    });
}

pub fn pill(ui: &mut egui::Ui, pal: &Palette, text: &str, fg: egui::Color32, bg: egui::Color32) {
    egui::Frame::none()
        .fill(bg)
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 70)))
        .rounding(egui::Rounding::same(999.0))
        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(11.0).strong().color(fg));
        });
    let _ = pal;
}

pub fn chip(ui: &mut egui::Ui, pal: &Palette, text: &str, selected: bool, rounding: f32) -> bool {
    let fill = if selected { pal.accent } else { pal.bg_card };
    let stroke = if selected { pal.accent } else { pal.border };
    let text_col = if selected { readable_on(pal.accent) } else { pal.text_primary };
    ui.add(
        egui::Button::new(egui::RichText::new(text).size(12.5).strong().color(text_col))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0_f32, stroke))
            .rounding(egui::Rounding::same(rounding.max(6.0) + 4.0))
            .min_size(egui::vec2(0.0, 30.0)),
    )
    .clicked()
}

pub fn progress_bar(
    ui: &mut egui::Ui,
    pal: &Palette,
    ratio: f32,
    text: &str,
    height: f32,
    rounding: f32,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, height), egui::Sense::hover());
    let r = rounding.max(5.0);
    ui.painter().rect(
        rect,
        egui::Rounding::same(r),
        pal.bg_panel,
        egui::Stroke::new(1.0_f32, pal.border),
    );
    let ratio = ratio.clamp(0.0, 1.0);
    if ratio > 0.0 {
        let fill_right = (rect.left() + rect.width() * ratio).max(rect.left() + 6.0).min(rect.right() - 3.0);
        let inner = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 3.0, rect.top() + 3.0),
            egui::pos2(fill_right, rect.bottom() - 3.0),
        );
        ui.painter().rect_filled(inner, egui::Rounding::same((r - 2.5).max(2.0)), pal.accent);
    }
    if !text.is_empty() {
        let txt_col = if ui.visuals().dark_mode {
            egui::Color32::from_rgb(248, 250, 252)
        } else {
            pal.text_primary
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(12.0),
            txt_col,
        );
    }
    resp
}

pub fn stat_tile(
    ui: &mut egui::Ui,
    pal: &Palette,
    rounding: f32,
    icon: &str,
    title: &str,
    value: &str,
) {
    egui::Frame::none()
        .fill(pal.bg_panel)
        .stroke(egui::Stroke::new(1.0_f32, pal.border))
        .rounding(egui::Rounding::same(rounding + 3.0))
        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (badge, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                ui.painter().rect_filled(badge, egui::Rounding::same(6.0), pal.accent_soft);
                ui.painter().text(
                    badge.center(),
                    egui::Align2::CENTER_CENTER,
                    icon,
                    egui::FontId::proportional(11.0),
                    pal.accent,
                );
                ui.add_space(2.0);
                ui.label(egui::RichText::new(title).small().strong().color(pal.text_secondary));
            });
            ui.add_space(5.0);
            ui.add(egui::Label::new(egui::RichText::new(value).strong().size(14.5)).wrap());
        });
}

pub fn nav_button(
    ui: &mut egui::Ui,
    pal: &Palette,
    selected: bool,
    icon: &str,
    label: &str,
    rounding: f32,
) -> bool {
    let w = ui.available_width();
    let h = 38.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let hovered = resp.hovered();
    let fill = if selected {
        pal.accent_soft
    } else if hovered {
        pal.bg_card_hover
    } else {
        pal.bg_card
    };
    let stroke = if selected {
        egui::Stroke::new(1.2_f32, pal.accent)
    } else if hovered {
        egui::Stroke::new(1.0_f32, pal.accent)
    } else {
        egui::Stroke::new(1.0_f32, pal.border)
    };
    ui.painter().rect(
        rect,
        egui::Rounding::same(rounding.max(6.0) + 4.0),
        fill,
        stroke,
    );
    if selected {
        let indicator = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 6.0, rect.center().y - 8.0),
            egui::vec2(3.0, 16.0),
        );
        ui.painter().rect_filled(indicator, egui::Rounding::same(2.0), pal.accent);
    }
    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 17.0, rect.center().y - 11.0),
        egui::vec2(22.0, 22.0),
    );
    ui.painter().rect_filled(
        icon_rect,
        egui::Rounding::same(7.0),
        if selected { pal.accent_soft } else { pal.bg_panel },
    );
    ui.painter().text(
        icon_rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(12.0),
        if selected { pal.accent } else { pal.text_secondary },
    );
    let text_col = if selected { pal.accent } else { pal.text_primary };
    ui.painter().text(
        egui::pos2(icon_rect.right() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        text_col,
    );
    resp.clicked()
}

pub fn tool_tile(
    ui: &mut egui::Ui,
    pal: &Palette,
    icon: &str,
    title: &str,
    active: bool,
    rounding: f32,
) -> bool {
    let w = ui.available_width();
    let h = 30.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let hovered = resp.hovered();
    let fill = if active {
        pal.accent_soft
    } else if hovered {
        pal.bg_card_hover
    } else {
        pal.bg_card
    };
    let stroke = if active {
        egui::Stroke::new(1.2_f32, pal.accent)
    } else if hovered {
        egui::Stroke::new(1.0_f32, pal.accent)
    } else {
        egui::Stroke::new(1.0_f32, pal.border)
    };
    ui.painter().rect(
        rect,
        egui::Rounding::same(rounding.max(5.0) + 3.0),
        fill,
        stroke,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 11.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("{}  {}", icon, title),
        egui::FontId::proportional(12.5),
        if active { pal.accent } else { pal.text_primary },
    );
    resp.clicked()
}
