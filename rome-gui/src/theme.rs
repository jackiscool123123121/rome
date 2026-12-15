use egui::{Color32, FontId, RichText, Stroke, TextStyle, Ui, Visuals};

pub const CANVAS: Color32 = Color32::from_rgb(16, 21, 23);
pub const SIDEBAR: Color32 = Color32::from_rgb(20, 27, 29);
pub const SURFACE: Color32 = Color32::from_rgb(25, 33, 36);
pub const FIELD: Color32 = Color32::from_rgb(15, 22, 24);
pub const BORDER: Color32 = Color32::from_rgb(49, 63, 66);
pub const TEXT: Color32 = Color32::from_rgb(235, 243, 242);
pub const MUTED: Color32 = Color32::from_rgb(164, 183, 183);
pub const ACCENT: Color32 = Color32::from_rgb(126, 234, 196);
pub const SELECTED: Color32 = Color32::from_rgb(32, 65, 57);
pub const WARNING: Color32 = Color32::from_rgb(245, 194, 122);
pub const DANGER: Color32 = Color32::from_rgb(255, 155, 150);

pub fn install(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 9.0);
    style.spacing.button_padding = egui::vec2(11.0, 6.0);
    style.spacing.interact_size.y = 31.0;
    style.spacing.text_edit_width = 280.0;
    style.text_styles = [
        (TextStyle::Small, FontId::proportional(12.0)),
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, FontId::proportional(14.0)),
        (TextStyle::Heading, FontId::proportional(20.0)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();
    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = CANVAS;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = FIELD;
    visuals.faint_bg_color = SIDEBAR;
    visuals.selection.bg_fill = SELECTED;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = DANGER;
    for (widget, fill, line) in [
        (&mut visuals.widgets.noninteractive, SURFACE, BORDER),
        (&mut visuals.widgets.inactive, SIDEBAR, BORDER),
        (&mut visuals.widgets.hovered, SELECTED, ACCENT),
        (&mut visuals.widgets.active, SELECTED, ACCENT),
        (&mut visuals.widgets.open, SIDEBAR, ACCENT),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0_f32, line);
        widget.fg_stroke.color = MUTED;
        widget.rounding = 6.0.into();
    }
    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn panel(fill: Color32, h: f32, v: f32) -> egui::Frame {
    egui::Frame::none()
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(h, v))
}

pub fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    panel(SURFACE, 18.0, 15.0)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(11.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

pub fn section(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(18.0).strong().color(TEXT));
}

pub fn primary(label: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label.into()).strong().color(FIELD))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
}

pub fn danger(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).color(DANGER)).stroke(Stroke::new(1.0_f32, DANGER))
}

pub fn progress(frac: f32, text: impl Into<String>) -> egui::ProgressBar {
    egui::ProgressBar::new(frac)
        .fill(SELECTED)
        .text(text.into())
}
