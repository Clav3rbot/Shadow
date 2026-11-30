use crate::theme::{ACCENT, ERROR, Mode, gray, tint};
use eframe::egui;
use std::path::PathBuf;

static ICONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Copy)]
pub struct Icon(char, &'static str);

pub const ICON_CLOSE: Icon = Icon('\u{E8BB}', "X");
pub const ICON_MINIMIZE: Icon = Icon('\u{E921}', "-");
pub const ICON_ZOOM_IN: Icon = Icon('\u{E8E8}', "A+");
pub const ICON_ZOOM_OUT: Icon = Icon('\u{E8E7}', "A-");
pub const ICON_CHAT: Icon = Icon('\u{E8BD}', "GPT");
pub const ICON_MIC: Icon = Icon('\u{E720}', "Voce");
pub const ICON_MIC_ON: Icon = Icon('\u{EC71}', "Voce");
pub const ICON_SETTINGS: Icon = Icon('\u{E713}', "Opzioni");
pub const ICON_LOCK: Icon = Icon('\u{E72E}', "");
pub const ICON_EYE: Icon = Icon('\u{E7B3}', "");
pub const ICON_AUTO: Icon = Icon('\u{E793}', "");
pub const ICON_DARK: Icon = Icon('\u{E708}', "");
pub const ICON_LIGHT: Icon = Icon('\u{E706}', "");

impl Mode {
    pub fn icon(self) -> Icon {
        match self {
            Self::Auto => ICON_AUTO,
            Self::Dark => ICON_DARK,
            Self::Light => ICON_LIGHT,
        }
    }
}

pub fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("semibold".into()))
}

fn icon_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("icons".into()))
}

pub fn install_fonts(ctx: &egui::Context) {
    use egui::FontFamily::{Name, Proportional};
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
    let mut fonts = egui::FontDefinitions::default();
    let load = |fonts: &mut egui::FontDefinitions, file: &str| {
        let bytes = std::fs::read(dir.join(file)).ok()?;
        fonts.font_data.insert(
            file.to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        Some(file.to_owned())
    };
    if let Some(font) = load(&mut fonts, "segoeui.ttf") {
        fonts
            .families
            .entry(Proportional)
            .or_default()
            .insert(0, font);
    }
    let body = fonts.families[&Proportional].clone();
    for (family, file) in [("semibold", "seguisb.ttf"), ("icons", "segmdl2.ttf")] {
        let loaded = load(&mut fonts, file);
        if family == "icons" {
            ICONS.store(loaded.is_some(), std::sync::atomic::Ordering::Relaxed);
        }
        // Dietro restano i font del testo: la famiglia esiste anche se il file manca.
        fonts.families.insert(
            Name(family.into()),
            loaded.into_iter().chain(body.clone()).collect(),
        );
    }
    ctx.set_fonts(fonts);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Active,
    Danger,
}

pub fn bar_button(ui: &mut egui::Ui, icon: Option<Icon>, text: &str, tone: Tone) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let (glyph, text) = match icon {
        Some(i) if ICONS.load(std::sync::atomic::Ordering::Relaxed) => (Some(i.0), text),
        Some(i) if text.is_empty() => (None, i.1),
        _ => (None, text),
    };
    let layout = |ui: &egui::Ui, color| {
        (!text.is_empty()).then(|| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), egui::FontId::proportional(12.5), color)
        })
    };
    let text_w = layout(ui, egui::Color32::WHITE).map_or(0.0, |g| g.size().x);
    let icon_w = if glyph.is_some() { 16.0 } else { 0.0 };
    let gap = if glyph.is_some() && text_w > 0.0 {
        5.0
    } else {
        0.0
    };
    let content = icon_w + gap + text_w;
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2((content + 14.0).max(28.0), 24.0),
        egui::Sense::click(),
    );

    let text_color = ui.visuals().text_color();
    let (fill, color) = match tone {
        Tone::Active => (ACCENT, egui::Color32::WHITE),
        Tone::Danger if resp.hovered() => {
            (egui::Color32::from_rgb(232, 17, 35), egui::Color32::WHITE)
        }
        _ if resp.is_pointer_button_down_on() => (tint(dark, 46), text_color),
        _ if resp.hovered() => (tint(dark, 26), text_color),
        _ => (egui::Color32::TRANSPARENT, text_color),
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    let mut x = rect.center().x - content / 2.0;
    if let Some(glyph) = glyph {
        ui.painter().text(
            egui::pos2(x + icon_w / 2.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            glyph,
            icon_font(14.0),
            color,
        );
        x += icon_w + gap;
    }
    if let Some(galley) = layout(ui, color) {
        let y = rect.center().y - galley.size().y / 2.0;
        ui.painter().galley(egui::pos2(x, y), galley, color);
    }
    resp
}

pub fn status_chip(ui: &mut egui::Ui, icon: Icon, text: &str, color: egui::Color32, tip: &str) {
    if ICONS.load(std::sync::atomic::Ordering::Relaxed) {
        ui.label(
            egui::RichText::new(icon.0)
                .font(icon_font(13.0))
                .color(color),
        )
        .on_hover_text(tip);
    }
    ui.label(egui::RichText::new(text).size(12.5).color(color))
        .on_hover_text(tip);
}

// Su misura: quello di egui da' a binario e maniglia lo stesso colore.
pub fn slim_slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(96.0, 24.0), egui::Sense::click_and_drag());
    let rail = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width() - 14.0, 3.0));
    if let Some(p) = resp.interact_pointer_pos() {
        *value = egui::remap_clamp(p.x, rail.x_range(), range.clone());
    }
    let knob = egui::pos2(
        egui::remap_clamp(*value, range, rail.x_range()),
        rail.center().y,
    );
    let dark = ui.visuals().dark_mode;
    let painter = ui.painter();
    painter.rect_filled(rail, 2.0, tint(dark, 46));
    painter.rect_filled(
        egui::Rect::from_min_max(rail.min, egui::pos2(knob.x, rail.max.y)),
        2.0,
        ACCENT,
    );
    let radius = if resp.hovered() || resp.dragged() {
        6.5
    } else {
        5.5
    };
    painter.circle_filled(knob, radius, ui.visuals().text_color());
    resp
}

// Un nome salvato fuori elenco resta: chi lo usa cerca il dispositivo che lo contiene.
pub fn device_combo(ui: &mut egui::Ui, id: &str, value: &mut String, devices: &[String]) {
    const DEFAULT: &str = "Predefinito di Windows";
    let shown = if value.is_empty() {
        DEFAULT
    } else {
        value.as_str()
    };
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width().min(300.0))
        .selected_text(shown.to_owned())
        .truncate()
        .show_ui(ui, |ui| {
            ui.selectable_value(value, String::new(), DEFAULT);
            for device in devices {
                ui.selectable_value(value, device.clone(), device);
            }
        });
}

// In un'area sua: nella barra di stato, a finestra stretta, veniva spinta fuori e non si ridimensionava piu'.
pub fn resize_grip(ctx: &egui::Context) {
    egui::Area::new(egui::Id::new("resize_grip"))
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-3.0, -3.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::drag());
            let color = gray(ui.visuals().dark_mode);
            let painter = ui.painter();
            for off in [7.0, 11.0] {
                painter.line_segment(
                    [
                        egui::pos2(rect.right() - off, rect.bottom() - 3.0),
                        egui::pos2(rect.right() - 3.0, rect.bottom() - off),
                    ],
                    egui::Stroke::new(1.2, color),
                );
            }
            let resp = resp.on_hover_text("Trascina per ridimensionare");

            let delta = ui.ctx().input(|i| i.pointer.delta());
            if resp.dragged() && delta != egui::Vec2::ZERO {
                let size = ui.ctx().viewport_rect().size() + delta;
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                        size.x.max(260.0),
                        size.y.max(200.0),
                    )));
            }
        });
}

pub fn error_mark(ui: &mut egui::Ui, error: &str) {
    if !error.is_empty() {
        ui.colored_label(ERROR, "!").on_hover_text(error);
    }
}
