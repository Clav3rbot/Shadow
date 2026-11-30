use crate::win;
use eframe::egui;
use egui::Color32;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Mode {
    #[default]
    Auto,
    Dark,
    Light,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Dark => "Scuro",
            Self::Light => "Chiaro",
        }
    }

    // Accetta le etichette salvate in opzioni.txt e i valori di SHADOW_THEME.
    pub fn parse(value: &str) -> Self {
        match value {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => [Self::Dark, Self::Light]
                .into_iter()
                .find(|m| m.label() == value)
                .unwrap_or_default(),
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Dark,
            Self::Dark => Self::Light,
            Self::Light => Self::Auto,
        }
    }
}

pub const ACCENT: Color32 = Color32::from_rgb(98, 134, 252);
pub const ERROR: Color32 = Color32::from_rgb(255, 92, 92);
pub const RADIUS: u8 = 12;

struct Palette {
    card: Color32,
    extreme_bg: Color32,
    faint_bg: Color32,
    text: Color32,
    warn: Color32,
    // Grigio fisso: weak() sul tema chiaro diventa quasi invisibile.
    gray: Color32,
}

const DARK: Palette = Palette {
    card: Color32::from_rgb(8, 8, 10),
    extreme_bg: Color32::from_rgb(24, 24, 28),
    faint_bg: Color32::from_rgb(32, 32, 38),
    text: Color32::WHITE,
    warn: Color32::from_rgb(240, 170, 60),
    gray: Color32::from_gray(150),
};

const LIGHT: Palette = Palette {
    card: Color32::from_rgb(248, 248, 252),
    extreme_bg: Color32::from_rgb(232, 232, 238),
    faint_bg: Color32::from_rgb(224, 224, 232),
    text: Color32::BLACK,
    warn: Color32::from_rgb(176, 100, 0),
    gray: Color32::from_gray(105),
};

fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

pub fn warn(dark: bool) -> Color32 {
    palette(dark).warn
}

pub fn gray(dark: bool) -> Color32 {
    palette(dark).gray
}

pub fn tint(dark: bool, alpha: u8) -> Color32 {
    if dark {
        Color32::from_white_alpha(alpha)
    } else {
        Color32::from_black_alpha(alpha)
    }
}

fn card_color(dark: bool, opacity: f32) -> Color32 {
    let a = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let base = palette(dark).card;
    let scale = |c: u8| ((c as u32 * a as u32) / 255) as u8;
    Color32::from_rgba_premultiplied(scale(base.r()), scale(base.g()), scale(base.b()), a)
}

// Soglie con isteresi per non far lampeggiare il tema; non si decide sul contrasto: bloccava il tema di partenza.
fn prefer_dark(backdrop_luma: f32, current_dark: bool) -> bool {
    if current_dark {
        backdrop_luma < 0.60
    } else {
        backdrop_luma < 0.40
    }
}

// Anche il disturbo: testo o foto sotto trasparono nelle lettere anche quando il contrasto medio basta.
fn min_opacity(luma: f32, spread: f32, dark: bool) -> f32 {
    const TARGET: f32 = 0.8;
    let for_contrast = if dark {
        // card nera, testo bianco: contrasto = 1 - (1-a)*luma
        1.0 - (1.0 - TARGET) / luma.max(1e-3)
    } else {
        // card bianca, testo nero: contrasto = a + (1-a)*luma
        (TARGET - luma) / (1.0 - luma).max(1e-3)
    };
    let for_noise = 0.35 + 0.6 * spread;
    for_contrast.max(for_noise).clamp(0.0, 1.0)
}

fn visuals(dark: bool) -> egui::Visuals {
    let p = palette(dark);
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.card;
    v.extreme_bg_color = p.extreme_bg;
    v.faint_bg_color = p.faint_bg;
    v.override_text_color = Some(p.text);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = egui::CornerRadius::same(6);
        w.bg_stroke = egui::Stroke::NONE;
    }
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, tint(dark, 34));
    v.selection.bg_fill = ACCENT;
    v.window_corner_radius = egui::CornerRadius::same(8);
    v.menu_corner_radius = egui::CornerRadius::same(8);
    v.window_stroke = egui::Stroke::new(1.0, tint(dark, 34));
    v
}

fn debug() -> bool {
    std::env::var_os("SHADOW_DEBUG").is_some()
}

// Il tema in uso, deciso a ogni frame dalla superficie sotto la finestra che un thread misura.
#[derive(Default)]
pub struct Theme {
    pub dark: bool,
    pub opacity: f32,
    pub card: Color32,
    backdrop: Arc<[AtomicU32; 2]>,
    hidden: Arc<AtomicBool>,
}

impl Theme {
    pub fn new(ctx: &egui::Context, mode: Mode) -> Self {
        let dark = mode != Mode::Light;
        ctx.set_visuals(visuals(dark));
        Self {
            dark,
            opacity: 1.0,
            card: palette(dark).card,
            ..Default::default()
        }
    }

    fn backdrop(&self) -> (f32, f32) {
        (
            f32::from_bits(self.backdrop[0].load(Relaxed)),
            f32::from_bits(self.backdrop[1].load(Relaxed)),
        )
    }

    #[cfg(test)]
    pub fn set_backdrop(&self, luma: f32, spread: f32) {
        self.backdrop[0].store(luma.to_bits(), Relaxed);
        self.backdrop[1].store(spread.to_bits(), Relaxed);
    }

    // Solo da esclusa dalla cattura la finestra si puo' misurare da dentro: vedi win::backdrop.
    pub fn set_hidden(&self, hidden: bool) {
        self.hidden.store(hidden, Relaxed);
    }

    // In un thread suo: legato al ridisegno, il cambio di tema era lento quanto il ciclo di repaint.
    pub fn watch(&self, ctx: &egui::Context) {
        let (ctx, backdrop, hidden) = (ctx.clone(), self.backdrop.clone(), self.hidden.clone());
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(120));
                let Some((luma, spread)) = win::backdrop(hidden.load(Relaxed)) else {
                    if debug() {
                        eprintln!("DBG backdrop: nessun campione");
                    }
                    continue;
                };
                if debug() {
                    eprintln!("DBG luma={luma:.3} spread={spread:.3}");
                }
                let old_luma = f32::from_bits(backdrop[0].swap(luma.to_bits(), Relaxed));
                let old_spread = f32::from_bits(backdrop[1].swap(spread.to_bits(), Relaxed));
                if (luma - old_luma).abs() > 0.02 || (spread - old_spread).abs() > 0.05 {
                    ctx.request_repaint();
                }
            }
        });
    }

    pub fn update(&mut self, ctx: &egui::Context, mode: Mode, opacity: f32) {
        let (luma, spread) = self.backdrop();
        let dark = match mode {
            Mode::Dark => true,
            Mode::Light => false,
            Mode::Auto => prefer_dark(luma, self.dark),
        };
        self.opacity = opacity.max(min_opacity(luma, spread, dark));

        if dark != self.dark {
            self.dark = dark;
            ctx.set_visuals(visuals(dark));
            if debug() {
                eprintln!(
                    "DBG tema -> {} (luma={luma:.3})",
                    if dark { "SCURO" } else { "CHIARO" }
                );
            }
        }
        self.card = card_color(dark, self.opacity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_follows_the_surface_below() {
        assert!(!prefer_dark(1.0, true));
        assert!(prefer_dark(0.05, false));
        assert!(prefer_dark(0.5, true));
        assert!(!prefer_dark(0.5, false));
    }

    #[test]
    fn opacity_rises_until_the_text_is_readable() {
        assert!(min_opacity(1.0, 0.0, true) > 0.75);
        assert_eq!(min_opacity(0.0, 0.0, true), 0.35);
        assert!(min_opacity(0.0, 0.0, false) > 0.75);
        assert_eq!(min_opacity(1.0, 0.0, false), 0.35);
        assert!(min_opacity(0.9, 0.8, false) > 0.8);
    }

    #[test]
    fn card_color_is_premultiplied_and_clamped() {
        assert_eq!(
            card_color(true, 1.0),
            Color32::from_rgba_premultiplied(8, 8, 10, 255)
        );
        assert_eq!(
            card_color(false, 0.5),
            Color32::from_rgba_premultiplied(124, 124, 126, 128)
        );
        assert_eq!(card_color(true, 2.0), card_color(true, 1.0));
        assert_eq!(
            card_color(false, -1.0),
            Color32::from_rgba_premultiplied(0, 0, 0, 0)
        );
    }

    #[test]
    fn theme_modes_cycle_with_their_labels() {
        let mut mode = Mode::default();
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(mode.label());
            mode = mode.next();
        }
        assert_eq!(seen, ["Auto", "Scuro", "Chiaro", "Auto"]);
    }

    #[test]
    fn theme_and_opacity_thresholds() {
        assert!(!prefer_dark(0.60, true));
        assert!(prefer_dark(0.5999, true));
        assert!(!prefer_dark(0.40, false));
        assert!(prefer_dark(0.3999, false));
        assert!((min_opacity(0.5, 0.0, true) - 0.6).abs() < 1e-6);
        assert!((min_opacity(0.5, 0.0, false) - 0.6).abs() < 1e-6);
        assert!((min_opacity(0.5, 1.0, true) - 0.95).abs() < 1e-6);
    }

    #[test]
    fn the_two_palettes_keep_their_colors() {
        let dark = visuals(true);
        assert_eq!(
            (dark.window_fill, dark.extreme_bg_color, dark.faint_bg_color),
            (
                Color32::from_rgb(8, 8, 10),
                Color32::from_rgb(24, 24, 28),
                Color32::from_rgb(32, 32, 38)
            )
        );
        assert_eq!(dark.override_text_color, Some(Color32::WHITE));
        let light = visuals(false);
        assert_eq!(
            (
                light.window_fill,
                light.extreme_bg_color,
                light.faint_bg_color
            ),
            (
                Color32::from_rgb(248, 248, 252),
                Color32::from_rgb(232, 232, 238),
                Color32::from_rgb(224, 224, 232)
            )
        );
        assert_eq!(light.override_text_color, Some(Color32::BLACK));
        assert_eq!(
            (warn(true), warn(false)),
            (
                Color32::from_rgb(240, 170, 60),
                Color32::from_rgb(176, 100, 0)
            )
        );
        assert_eq!(
            (gray(true), gray(false)),
            (Color32::from_gray(150), Color32::from_gray(105))
        );
    }
}
