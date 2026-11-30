#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::path::PathBuf;

mod browser;
mod doc;
mod store;
mod theme;
mod voice;
mod widgets;
mod win;
use doc::Doc;
use store::Options;
use theme::{ACCENT, RADIUS, Theme, gray, tint, warn};
use voice::Voice;
use widgets::*;

const TITLE: &str = "Shadow";
const ZOOM_STEP: f32 = 0.1;
const SIZE: [f32; 2] = [600.0, 749.0];

#[derive(Default)]
struct App {
    doc: Doc,
    path: Option<PathBuf>,
    hidden: Option<bool>,
    options: Options,
    theme: Theme,
    browser_error: String,
    voice: Voice,
    saved_window: [f32; 4],
    logo: Option<egui::TextureHandle>,
    show_options: bool,
    saved_options: String,
    inputs: Vec<String>,
    outputs: Vec<String>,
}

impl App {
    fn new(ctx: &egui::Context, options: Options) -> Self {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        install_fonts(ctx);
        // Niente selezione: sopra il testo il cursore diventerebbe un I-beam e le righe si evidenzierebbero.
        ctx.all_styles_mut(|style| {
            style.interaction.selectable_labels = false;
            style.interaction.multi_widget_text_select = false;
        });
        App {
            theme: Theme::new(ctx, options.mode),
            options,
            ..Default::default()
        }
    }

    fn load(&mut self, path: PathBuf) {
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                self.doc = Doc::parse(&text);
                store::remember_document(&path, &self.doc.units);
                self.path = Some(path);
            }
            Err(e) => {
                self.doc = Doc::parse(&format!(
                    "# Errore\n\nImpossibile leggere `{}`:\n\n```\n{e}\n```",
                    path.display()
                ))
            }
        }
    }

    fn zoom_by(&mut self, step: f32) {
        self.set_zoom(self.options.zoom + step);
    }

    fn set_zoom(&mut self, zoom: f32) {
        self.options.zoom = zoom.clamp(0.5, 5.0);
    }

    fn options_ui(&mut self, ui: &mut egui::Ui) {
        let dark = self.theme.dark;
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.label(egui::RichText::new(text).size(12.0).color(gray(dark)));
        };
        let section = |ui: &mut egui::Ui, title: &str| {
            ui.add_space(16.0);
            ui.label(egui::RichText::new(title).size(11.0).color(ACCENT));
            ui.add_space(4.0);
        };
        let grid = |id: &str| {
            egui::Grid::new(id)
                .num_columns(2)
                .spacing([16.0, 8.0])
                .min_col_width(96.0)
        };

        let title = semibold(18.0);
        ui.label(egui::RichText::new("Opzioni").font(title));

        section(ui, "SEGUI LA VOCE");
        grid("voce").show(ui, |ui| {
            ui.label("Microfono");
            device_combo(
                ui,
                "voce_microfono",
                &mut self.options.voice_mic,
                &self.inputs,
            );
            ui.end_row();
            ui.label("Modello");
            let model = &mut self.options.voice_model;
            egui::ComboBox::from_id_salt("voce_modello")
                .width(ui.available_width().min(300.0))
                .selected_text(model.clone())
                .show_ui(ui, |ui| {
                    for name in voice::MODELS {
                        ui.selectable_value(model, name.to_owned(), name);
                    }
                });
            ui.end_row();
        });
        note(
            ui,
            "Valgono dal prossimo avvio dell'ascolto. I modelli .en capiscono solo l'inglese; un modello nuovo viene scaricato al primo uso.",
        );

        section(ui, "CHATGPT");
        grid("gpt").show(ui, |ui| {
            ui.label("Microfono");
            device_combo(ui, "gpt_microfono", &mut self.options.gpt_mic, &self.inputs);
            ui.end_row();
            ui.label("Uscita audio");
            device_combo(
                ui,
                "gpt_uscita",
                &mut self.options.gpt_speaker,
                &self.outputs,
            );
            ui.end_row();
        });
        note(
            ui,
            "Valgono alla prima apertura di ChatGPT: se e' gia' stato aperto, dal prossimo avvio di Shadow.",
        );

        section(ui, "SCORCIATOIE");
        grid("tasti").show(ui, |ui| {
            for (keys, what) in [
                (voice::HOTKEY, "segui la voce, da qualunque finestra"),
                (
                    "Ctrl + rotella",
                    "dimensione del testo (anche Ctrl + e Ctrl -)",
                ),
                ("F5", "ricarica il file"),
            ] {
                ui.label(keys);
                ui.label(egui::RichText::new(what).color(gray(dark)));
                ui.end_row();
            }
        });
        ui.add_space(8.0);
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) -> egui::Rect {
        let dark = self.theme.dark;
        let status = egui::Frame::new()
            .fill(self.theme.card)
            .corner_radius(egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: RADIUS,
                se: RADIUS,
            })
            .inner_margin(egui::Margin::symmetric(10, 5));
        egui::Panel::bottom("status")
            .frame(status)
            .show_separator_line(false)
            .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                match self.hidden {
                    Some(true) => {
                        status_chip(ui, ICON_LOCK, "Nascosto", gray(dark), "Esclusa dalla cattura schermo")
                    }
                    _ => status_chip(
                        ui,
                        ICON_EYE,
                        "Visibile",
                        warn(dark),
                        "Cattura NON bloccata: serve Windows 10 2004+",
                    ),
                }
                ui.separator();
                if bar_button(ui, Some(self.options.mode.icon()), self.options.mode.label(), Tone::Plain)
                    .on_hover_text("Tema: Auto segue la superficie sotto la finestra")
                    .clicked()
                {
                    self.options.mode = self.options.mode.next();
                }
                ui.separator();
                let tip = "Quanto il fondo copre cio' che sta dietro";
                ui.label(egui::RichText::new("Sfondo").size(12.5).color(gray(dark)))
                    .on_hover_text(tip);
                slim_slider(ui, &mut self.options.opacity, 0.25..=1.0).on_hover_text(tip);
                let percent = format!("{:.0}%", self.theme.opacity * 100.0);
                if self.theme.opacity > self.options.opacity + 0.01 {
                    ui.label(egui::RichText::new(percent).size(12.5).color(warn(dark)))
                        .on_hover_text(
                            "Alzata: sotto questa soglia il testo non si legge sulla superficie attuale",
                        );
                } else {
                    ui.label(egui::RichText::new(percent).size(12.5).color(gray(dark)));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(16.0);
                    let tone = if self.show_options { Tone::Active } else { Tone::Plain };
                    if bar_button(ui, Some(ICON_SETTINGS), "", tone)
                        .on_hover_text("Opzioni")
                        .clicked()
                    {
                        self.show_options = !self.show_options;
                        if self.show_options {
                            self.inputs = win::audio_devices(true);
                            self.outputs = win::audio_devices(false);
                        }
                    }
                });
            });
        })
        .response
        .rect
    }

    fn title_bar(&mut self, ui: &mut egui::Ui) -> egui::Rect {
        let bar = egui::Frame::new()
            .fill(self.theme.card)
            .corner_radius(egui::CornerRadius {
                nw: RADIUS,
                ne: RADIUS,
                sw: 0,
                se: 0,
            })
            .inner_margin(egui::Margin::symmetric(8, 6));

        // La riga di egui starebbe fuori dalla card, su una striscia trasparente: la disegna ui().
        egui::Panel::top("titlebar")
            .frame(bar)
            .show_separator_line(false)
            .show(ui, |ui| {
                // Prima dei pulsanti: fra widget sovrapposti vince l'ultimo registrato, e il drag si mangerebbe i clic.
                let drag = ui.interact(
                    ui.max_rect(),
                    ui.id().with("drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag.is_pointer_button_down_on() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                // Prima i pulsanti, da destra: al titolo resta lo spazio che avanza, e li' si tronca.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if bar_button(ui, Some(ICON_CLOSE), "", Tone::Danger)
                        .on_hover_text("Chiudi")
                        .clicked()
                    {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if bar_button(ui, Some(ICON_MINIMIZE), "", Tone::Plain)
                        .on_hover_text("Riduci a icona")
                        .clicked()
                    {
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    ui.separator();

                    let zoom = self.options.zoom;
                    if bar_button(ui, Some(ICON_ZOOM_IN), "", Tone::Plain)
                        .on_hover_text("Ingrandisci il testo (Ctrl +)")
                        .clicked()
                    {
                        self.zoom_by(ZOOM_STEP);
                    }
                    if bar_button(ui, None, &format!("{:.0}%", zoom * 100.0), Tone::Plain)
                        .on_hover_text("Torna al 100% (Ctrl+rotella per lo zoom)")
                        .clicked()
                    {
                        self.set_zoom(1.0);
                    }
                    if bar_button(ui, Some(ICON_ZOOM_OUT), "", Tone::Plain)
                        .on_hover_text("Rimpicciolisci il testo (Ctrl -)")
                        .clicked()
                    {
                        self.zoom_by(-ZOOM_STEP);
                    }
                    ui.separator();
                    if bar_button(ui, Some(ICON_CHAT), "", Tone::Plain)
                        .on_hover_text("Apri o nascondi ChatGPT")
                        .clicked()
                    {
                        let hidden = self.hidden == Some(true);
                        let (mic, speaker) = (&self.options.gpt_mic, &self.options.gpt_speaker);
                        self.browser_error = browser::toggle(hidden, mic, speaker)
                            .err()
                            .unwrap_or_default();
                    }
                    error_mark(ui, &self.browser_error);
                    let (mic, tone) = if self.voice.is_on() {
                        (ICON_MIC_ON, Tone::Active)
                    } else {
                        (ICON_MIC, Tone::Plain)
                    };
                    if bar_button(ui, Some(mic), "", tone)
                        .on_hover_text(format!("Scorri seguendo la voce ({})", voice::HOTKEY))
                        .clicked()
                    {
                        self.voice.toggle(&self.options);
                    }
                    error_mark(ui, &self.voice.error);

                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_space(2.0);
                        if let Some(logo) = &self.logo {
                            ui.image((logo.id(), egui::vec2(18.0, 18.0)));
                        }
                        let name = self.path.as_ref().and_then(|p| p.file_name());
                        let title = name.map_or(TITLE.into(), |n| n.to_string_lossy());
                        let title = egui::RichText::new(title).font(semibold(13.0));
                        let label = ui.add(egui::Label::new(title).truncate());
                        if let Some(p) = &self.path {
                            label.on_hover_text(p.display().to_string());
                        }
                    });
                });
            })
            .response
            .rect
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.voice.check();

        self.hidden =
            win::keep_out_of_capture(self.hidden, std::env::var_os("SHADOW_NO_HIDE").is_none());
        if let Some(hidden) = self.hidden {
            self.theme.set_hidden(hidden);
        }
        // Sempre la freccia: il cambio di puntatore si vede in condivisione anche quando la finestra no.
        ctx.set_cursor_icon(egui::CursorIcon::Default);
        self.theme
            .update(&ctx, self.options.mode, self.options.opacity);

        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            self.load(f.path().to_path_buf());
        }

        if self.voice.take_press() {
            self.voice.toggle(&self.options);
        }

        // Si salva a tasto rilasciato: durante un trascinamento si scriverebbe a ogni frame.
        let geom = ctx.input(|i| {
            let v = i.viewport();
            Some((v.outer_rect?, v.inner_rect?, i.pointer.any_down()))
        });
        if let Some((outer, inner, false)) = geom {
            let state = [outer.min.x, outer.min.y, inner.width(), inner.height()];
            if state != self.saved_window {
                store::save_window(state);
                self.saved_window = state;
            }
            // Il testo e non i valori: NaN non e' mai uguale a se stesso e si riscriverebbe a ogni frame.
            let options = self.options.to_text();
            if options != self.saved_options {
                self.options.save();
                self.saved_options = options;
            }
        }

        if ctx.input(|i| i.key_pressed(egui::Key::F5))
            && let Some(p) = self.path.clone()
        {
            self.load(p);
        }

        // Con Ctrl la rotella finisce in zoom_delta(), non in smooth_scroll_delta: va applicata a mano.
        let dz = ctx.input(|i| i.zoom_delta());
        if dz != 1.0 {
            self.set_zoom(self.options.zoom * dz);
        }
        // Ctrl +/- li gestiamo noi: lo zoom di egui ingrandirebbe anche la barra.
        let (plus, minus) = ctx.input_mut(|i| {
            let plus = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Plus)
                || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Equals);
            (
                plus,
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Minus),
            )
        });
        if plus {
            self.zoom_by(ZOOM_STEP);
        }
        if minus {
            self.zoom_by(-ZOOM_STEP);
        }

        let header = self.title_bar(ui);

        let footer = self.status_bar(ui);

        // Misurata fuori dallo ScrollArea: in uno scroll orizzontale available_width() e' infinita e nulla va a capo.
        let content_width = (ui.available_width() - 36.0).max(120.0);
        let margin = egui::Margin {
            left: 18,
            right: 18,
            top: 8,
            bottom: 12,
        };
        let min_height = ui.available_height() - margin.sum().y;
        let card = egui::Frame::new()
            .fill(self.theme.card)
            .inner_margin(margin);
        let scroll = egui::ScrollArea::vertical()
            // Uno scorrimento a parte: aprire le opzioni non fa perdere il punto del documento.
            .id_salt(self.show_options);
        scroll.show(ui, |ui| {
            card.show(ui, |ui| {
                ui.set_width(content_width);
                ui.set_min_height(min_height);
                let zoom = if self.show_options {
                    1.0
                } else {
                    self.options.zoom
                };
                for font in ui.style_mut().text_styles.values_mut() {
                    font.size *= zoom;
                }
                if self.show_options {
                    self.options_ui(ui);
                } else if self.doc.text.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        if let Some(logo) = &self.logo {
                            ui.image((logo.id(), egui::vec2(64.0, 64.0)));
                        }
                        ui.add_space(8.0);
                        ui.heading(TITLE);
                        ui.label("Trascina un file Markdown nella finestra.");
                        ui.add_space(8.0);
                        let hint =
                            "F5 ricarica · Ctrl+rotella zoom · slider in basso = trasparenza";
                        ui.label(egui::RichText::new(hint).color(gray(self.theme.dark)));
                        ui.add_space(20.0);
                    });
                } else {
                    let (followed, scroll) = self.voice.follow();
                    self.doc
                        .show(ui, content_width, self.theme.dark, followed, scroll);
                }
            });
        });

        // Disegnati per ultimi: stanno sopra il testo che scorre.
        let line = egui::Stroke::new(1.0, tint(self.theme.dark, 28));
        let painter = ui.painter();
        painter.hline(header.x_range(), header.bottom(), line);
        painter.hline(footer.x_range(), footer.top(), line);
        painter.rect_stroke(header.union(footer), RADIUS, line, egui::StrokeKind::Inside);

        resize_grip(&ctx);
        win::present_frame(&ctx);
    }
}

fn main() -> eframe::Result {
    let arg = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .or_else(store::recall_last_file);
    let saved = store::recall_window();
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/shadow.png")).expect("icona");
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_icon(icon.clone())
        .with_inner_size(saved.map_or(SIZE, |s| [s[2], s[3]]));
    if let Some(s) = saved {
        viewport = viewport.with_position([s[0], s[1]]);
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_always_on_top()
            .with_decorations(false)
            .with_taskbar(false)
            .with_transparent(true),
        // Glow: lo swapchain flip di DX12 non e' supportato sulle layered window.
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            // Con le mipmap il logo resta pulito anche a 18 punti.
            let logo = cc.egui_ctx.load_texture(
                "logo",
                egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                ),
                egui::TextureOptions {
                    mipmap_mode: Some(egui::TextureFilter::Linear),
                    ..egui::TextureOptions::LINEAR
                },
            );
            let mut app = App::new(&cc.egui_ctx, Options::recall());
            app.logo = Some(logo);
            app.theme.watch(&cc.egui_ctx);
            app.voice.listen(&cc.egui_ctx);
            if let Some(p) = arg {
                app.load(p);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod baseline {
    use super::*;
    use crate::theme::Mode;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use std::io::Write;
    use store::tests::isolated;

    // Come in main(), senza thread, logo e opzioni salvate.
    fn window() -> Harness<'static, App> {
        Harness::builder()
            .with_size(egui::Vec2::from(SIZE))
            .build_eframe(|cc| App::new(&cc.egui_ctx, Options::default()))
    }

    fn texts(h: &Harness<App>) -> Vec<String> {
        h.root()
            .children_recursive()
            .filter(|n| n.accesskit_node().role() != egui::accesskit::Role::TextRun)
            .filter_map(|n| n.accesskit_node().value())
            .map(|t| t.trim().to_owned())
            // Le icone di Segoe MDL2 stanno nell'area privata di Unicode.
            .filter(|t| !t.is_empty() && !t.chars().all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c)))
            .collect()
    }

    const ZOOM_OUT: (f32, f32) = (426.0, 18.0);
    const ZOOM_RESET: (f32, f32) = (465.0, 18.0);
    const ZOOM_IN: (f32, f32) = (505.0, 18.0);
    const THEME: (f32, f32) = (116.0, 732.0);
    const SLIDER_MIN: (f32, f32) = (212.0, 732.0);
    const SLIDER_MAX: (f32, f32) = (306.0, 732.0);
    const OPTIONS: (f32, f32) = (559.0, 732.0);

    fn click(h: &mut Harness<App>, (x, y): (f32, f32)) {
        let pos = egui::pos2(x, y);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        h.event(egui::Event::PointerMoved(pos));
        h.event(button(true));
        h.step();
        h.event(button(false));
        h.run();
    }

    #[derive(Debug)]
    struct Dropped(PathBuf);

    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }

    fn drop_file(h: &mut Harness<App>, path: &std::path::Path) {
        h.input_mut()
            .dropped_files
            .push(std::sync::Arc::new(Dropped(path.to_owned())));
        h.run();
    }

    const EMPTY: [&str; 7] = [
        "Shadow",
        "Visibile",
        "Sfondo",
        "95%",
        "Shadow",
        "Trascina un file Markdown nella finestra.",
        "F5 ricarica · Ctrl+rotella zoom · slider in basso = trasparenza",
    ];

    const DOC: &str = "# Titolo\n\nPrimo paragrafo.\n\n%% Nota %%\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nUltimo.\n";

    fn shapes(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|s| shapes(s, out)),
            s => out.push(s.clone()),
        }
    }

    // Il testo accanto alla barra blu del paragrafo seguito, con il suo rettangolo.
    fn followed(h: &Harness<App>) -> Option<(String, egui::Rect)> {
        let mut all = Vec::new();
        h.output()
            .shapes
            .iter()
            .for_each(|c| shapes(&c.shape, &mut all));
        let marks: Vec<egui::Rect> = all
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r)
                    if r.fill == ACCENT && r.rect.width() == 3.0 && r.rect.height() > 3.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        assert!(marks.len() <= 1, "{marks:?}");
        let mark = marks.first()?;
        h.root()
            .children_recursive()
            .filter(|n| n.accesskit_node().role() != egui::accesskit::Role::TextRun)
            .filter(|n| n.accesskit_node().bounding_box().is_some())
            .filter(|n| {
                n.rect().left() > mark.right() && mark.y_range().contains(n.rect().center().y)
            })
            .find_map(|n| {
                let text = n.accesskit_node().value()?.trim().to_owned();
                (!text.is_empty()).then(|| (text, n.rect()))
            })
    }

    fn text_color(h: &Harness<App>, text: &str) -> Option<egui::Color32> {
        let mut all = Vec::new();
        h.output()
            .shapes
            .iter()
            .for_each(|c| shapes(&c.shape, &mut all));
        all.iter().find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == text => Some(
                t.override_text_color
                    .unwrap_or(t.galley.job.sections[0].format.color),
            ),
            _ => None,
        })
    }

    #[test]
    fn voice_highlights_and_scrolls_to_the_paragraph_heard() {
        let (_disk, dir) = isolated();
        let doc = dir.join("copione.md");
        let long: String = (1..=40).map(|n| format!("Paragrafo {n}.\n\n")).collect();
        std::fs::write(&doc, format!("{DOC}\n{long}")).unwrap();
        let mut h = window();
        drop_file(&mut h, &doc);
        assert_eq!(followed(&h), None);
        for (unit, text) in [
            (43, Some("Paragrafo 40.")),
            (0, Some("Titolo")),
            (1, Some("Primo paragrafo.")),
            (2, Some("a")),
            (3, Some("Ultimo.")),
            (30, Some("Paragrafo 27.")),
            (4, Some("Paragrafo 1.")),
        ] {
            h.state().voice.hear(unit);
            h.run();
            let seen = followed(&h);
            assert_eq!(
                seen.as_ref().map(|(t, _)| t.as_str()),
                text,
                "unita' {unit}"
            );
            if let Some((_, rect)) = seen {
                assert!(
                    rect.top() >= 36.0 && rect.bottom() <= 712.0,
                    "unita' {unit} fuori vista: {rect:?}"
                );
            }
            if unit == 3 {
                assert_eq!(text_color(&h, "1"), Some(gray(true)));
                assert_eq!(text_color(&h, "Ultimo."), Some(egui::Color32::WHITE));
            }
            if unit == 4 {
                assert_eq!(text_color(&h, "Ultimo."), Some(gray(true)));
                assert_eq!(text_color(&h, "Paragrafo 1."), Some(egui::Color32::WHITE));
                assert_eq!(text_color(&h, "Paragrafo 2."), Some(egui::Color32::WHITE));
            }
        }
    }

    #[test]
    fn a_voice_script_that_ends_is_reported_even_with_the_options_open() {
        let _disk = isolated();
        let mut h = window();
        h.run();
        click(&mut h, OPTIONS);
        let script = std::process::Command::new("python")
            .args(["-I", "-c", "raise SystemExit(3)"])
            .spawn()
            .unwrap();
        h.state_mut().voice.adopt(script);
        for _ in 0..100 {
            h.run();
            if !h.state().voice.error.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            h.state().voice.error.starts_with("ascolto terminato"),
            "{:?}",
            h.state().voice.error
        );
        assert!(!h.state().voice.is_on());
        assert!(texts(&h).contains(&"!".to_owned()));
    }

    #[test]
    fn the_paragraph_heard_with_the_options_open_is_reached_when_they_close() {
        let (_disk, dir) = isolated();
        let doc = dir.join("copione.md");
        let long: String = (1..=40).map(|n| format!("Paragrafo {n}.\n\n")).collect();
        std::fs::write(&doc, long).unwrap();
        let mut h = window();
        drop_file(&mut h, &doc);
        click(&mut h, OPTIONS);
        h.state().voice.hear(39);
        h.run();
        click(&mut h, OPTIONS);
        let (text, rect) = followed(&h).expect("nessun paragrafo seguito");
        assert_eq!(text, "Paragrafo 40.");
        assert!(
            rect.top() >= 36.0 && rect.bottom() <= 712.0,
            "fuori vista: {rect:?}"
        );
    }

    #[test]
    fn window_and_options_are_saved_once_even_with_a_nan_background() {
        let (_disk, dir) = isolated();
        let mut h = window();
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::Vec2::from(SIZE));
        let viewport = h
            .input_mut()
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default();
        (viewport.outer_rect, viewport.inner_rect) = (Some(rect), Some(rect));
        h.state_mut().options.opacity = f32::NAN;
        h.run();
        assert_eq!(
            std::fs::read_to_string(dir.join("finestra.txt")).unwrap(),
            "10 20 600 749"
        );
        assert!(
            std::fs::read_to_string(dir.join("opzioni.txt"))
                .unwrap()
                .contains("\nsfondo=NaN\n")
        );
        std::fs::remove_file(dir.join("opzioni.txt")).unwrap();
        h.run();
        assert!(!dir.join("opzioni.txt").exists());
    }

    #[test]
    fn empty_window_explains_how_to_start() {
        let _disk = isolated();
        let mut h = window();
        h.run();
        assert_eq!(texts(&h), EMPTY);
    }

    #[test]
    fn dropped_file_is_shown_remembered_and_reloaded_with_f5() {
        let (_disk, dir) = isolated();
        let doc = dir.join("copione.md");
        std::fs::write(&doc, DOC).unwrap();
        let mut h = window();
        drop_file(&mut h, &doc);
        assert_eq!(
            texts(&h),
            [
                "copione.md",
                "Visibile",
                "Sfondo",
                "95%",
                "Titolo",
                "Primo paragrafo.",
                "Nota",
                "a",
                "b",
                "1",
                "2",
                "Ultimo."
            ]
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("last.txt")).unwrap(),
            doc.to_string_lossy()
        );

        std::fs::write(&doc, "Testo nuovo.\n").unwrap();
        h.key_press(egui::Key::F5);
        h.run();
        assert_eq!(
            texts(&h),
            ["copione.md", "Visibile", "Sfondo", "95%", "Testo nuovo."]
        );
    }

    #[test]
    fn unreadable_file_shows_the_error_and_is_not_remembered() {
        let (_disk, dir) = isolated();
        let mut h = window();
        drop_file(&mut h, &dir.join("manca.md"));
        let shown = texts(&h);
        assert_eq!(
            shown[..5],
            ["Shadow", "Visibile", "Sfondo", "95%", "Errore"]
        );
        assert!(
            shown.iter().any(|t| t.starts_with("Impossibile leggere")),
            "{shown:?}"
        );
        assert!(!dir.join("last.txt").exists());
    }

    #[test]
    fn zoom_follows_keys_wheel_and_buttons_within_limits() {
        let _disk = isolated();
        let mut h = window();
        h.run();
        let zoom = |h: &Harness<App>| (h.state().options.zoom * 100.0).round() as i32;
        let key = |h: &mut Harness<App>, key| {
            h.key_press_modifiers(egui::Modifiers::COMMAND, key);
            h.run();
        };
        assert_eq!(zoom(&h), 120);
        key(&mut h, egui::Key::Plus);
        assert_eq!(zoom(&h), 130);
        key(&mut h, egui::Key::Equals);
        assert_eq!(zoom(&h), 140);
        key(&mut h, egui::Key::Minus);
        assert_eq!(zoom(&h), 130);
        click(&mut h, ZOOM_IN);
        assert_eq!(zoom(&h), 140);
        click(&mut h, ZOOM_OUT);
        assert_eq!(zoom(&h), 130);
        click(&mut h, ZOOM_RESET);
        assert_eq!(zoom(&h), 100);
        h.event(egui::Event::Zoom(2.0));
        h.run();
        assert_eq!(zoom(&h), 200);
        for _ in 0..3 {
            h.event(egui::Event::Zoom(2.0));
            h.run();
        }
        assert_eq!(zoom(&h), 500);
        for _ in 0..60 {
            key(&mut h, egui::Key::Minus);
        }
        assert_eq!(zoom(&h), 50);
    }

    #[test]
    fn theme_button_cycles_and_auto_follows_the_surface_below() {
        let _disk = isolated();
        let mut h = window();
        h.run();
        let dark = |h: &Harness<App>| h.ctx.global_style().visuals.dark_mode;
        assert!(h.state().options.mode == Mode::Auto && dark(&h));
        h.state().theme.set_backdrop(0.9, 0.0);
        h.run();
        assert!(!dark(&h));
        h.state().theme.set_backdrop(0.1, 0.0);
        h.run();
        assert!(dark(&h));

        click(&mut h, THEME);
        assert!(h.state().options.mode == Mode::Dark);
        h.state().theme.set_backdrop(0.9, 0.0);
        h.run();
        assert!(dark(&h));
        click(&mut h, THEME);
        assert!(h.state().options.mode == Mode::Light && !dark(&h));
        h.state().theme.set_backdrop(0.1, 0.0);
        h.run();
        assert!(!dark(&h));
        click(&mut h, THEME);
        assert!(h.state().options.mode == Mode::Auto && dark(&h));
    }

    #[test]
    fn background_slider_and_its_readability_floor() {
        let _disk = isolated();
        let mut h = window();
        h.run();
        click(&mut h, SLIDER_MIN);
        assert_eq!(h.state().options.opacity, 0.25);
        assert!(texts(&h).contains(&"35%".to_owned()));
        h.state_mut().options.mode = Mode::Dark;
        h.state().theme.set_backdrop(1.0, 0.0);
        h.run();
        assert!(texts(&h).contains(&"80%".to_owned()));
        click(&mut h, SLIDER_MAX);
        assert_eq!(h.state().options.opacity, 1.0);
        assert!(texts(&h).contains(&"100%".to_owned()));
    }

    #[test]
    fn options_panel_lists_devices_models_and_shortcuts() {
        let _disk = isolated();
        let mut h = window();
        h.run();
        click(&mut h, OPTIONS);
        assert_eq!(
            texts(&h),
            [
                "Shadow",
                "Visibile",
                "Sfondo",
                "95%",
                "Opzioni",
                "SEGUI LA VOCE",
                "Microfono",
                "Predefinito di Windows",
                "Modello",
                "small.en",
                "Valgono dal prossimo avvio dell'ascolto. I modelli .en capiscono solo l'inglese; un modello nuovo viene scaricato al primo uso.",
                "CHATGPT",
                "Microfono",
                "Voicemeeter Out B2",
                "Uscita audio",
                "Voicemeeter AUX Input",
                "Valgono alla prima apertura di ChatGPT: se e' gia' stato aperto, dal prossimo avvio di Shadow.",
                "SCORCIATOIE",
                "Ctrl+Alt+V",
                "segui la voce, da qualunque finestra",
                "Ctrl + rotella",
                "dimensione del testo (anche Ctrl + e Ctrl -)",
                "F5",
                "ricarica il file",
            ]
        );

        h.get(egui_kittest::kittest::By::new().value("small.en"))
            .click();
        h.run();
        h.get_by_label("large-v3-turbo").click();
        h.run();
        assert_eq!(h.state().options.voice_model, "large-v3-turbo");
        assert!(
            h.state()
                .options
                .to_text()
                .contains("\nvoce_modello=large-v3-turbo\n")
        );

        click(&mut h, OPTIONS);
        assert_eq!(texts(&h), EMPTY);
    }

    // Come Doc::show: ogni paragrafo di testo e ogni tabella sono un'unita', le note no.
    fn units_as_shown(text: &str) -> Vec<String> {
        let doc = Doc::parse(text);
        doc.blocks
            .iter()
            .flat_map(|block| match block {
                doc::Block::Md { units, .. } => doc.units[units.clone()]
                    .iter()
                    .map(|u| u.trim_end().to_owned())
                    .collect(),
                doc::Block::Table { .. } => vec!["<tabella>".to_owned()],
                doc::Block::Note(_) => Vec::new(),
            })
            .collect()
    }

    // Cio' che segui_voce.py legge dal file che Shadow gli scrive.
    fn units_heard(text: &str) -> Vec<String> {
        let file = store::units_text(
            std::path::Path::new(r"C:\copione.md"),
            &Doc::parse(text).units,
        );
        let script = "import sys\nsys.path.insert(0, sys.argv[1])\nimport segui_voce\n\
            path, units = segui_voce.paragrafi(sys.stdin.buffer.read().decode('utf-8'))\n\
            assert path == 'C:\\\\copione.md', path\n\
            out = '\\x1e'.join('<tabella>' if u.startswith('|') else u for u in units)\n\
            sys.stdout.buffer.write(out.encode('utf-8'))\n";
        let out = python(script, &[], &file);
        if out.is_empty() {
            return Vec::new();
        }
        out.split('\u{1e}').map(str::to_owned).collect()
    }

    // Lo script riceve come primo argomento la cartella del progetto, per importare segui_voce e i suoi test.
    fn python(script: &str, args: &[&str], input: &str) -> String {
        let mut child = std::process::Command::new("python")
            .args(["-I", "-c", script, env!("CARGO_MANIFEST_DIR")])
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("python non avviato");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    // Cosa manda lo script alla fine di ogni unita' letta, ascoltando una lettura simulata con esitazioni ed errori.
    fn units_followed(md: &str, read: &[usize], seed: u32) -> Vec<Option<usize>> {
        let file = store::units_text(
            std::path::Path::new(r"C:\copione.md"),
            &Doc::parse(md).units,
        );
        let script = r#"
import sys
sys.path.insert(0, sys.argv[1])
import segui_voce, test_segui_voce as t
_, unita = segui_voce.paragrafi(sys.stdin.buffer.read().decode("utf-8"))
lette = [int(k) for k in sys.argv[2].split(",")]
fine = {}
for letta, _, mandata in t.ascolta([(k, unita[k]) for k in lette], int(sys.argv[3]), unita=unita):
    fine[letta] = mandata
print(" ".join(str(fine[k]) for k in lette))
"#;
        let read_arg = read
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        python(script, &[&read_arg, &seed.to_string()], &file)
            .split_whitespace()
            .map(|u| u.parse().ok())
            .collect()
    }

    #[test]
    fn the_window_highlights_the_paragraph_being_read() {
        let md = "%% Slide 1 %%\n\n# Defending small companies\n\n\
            Good morning everyone, and thank you for being here today. My name is Anna, and I work with small companies hit by automated attacks.\n\n\
            %% Slide 2 %%\n\
            Last year our team looked at how these companies defend themselves, from bakeries to law firms.\n\
            | Year | Attacks |\n|---|---|\n| 2024 | twelve thousand |\n| 2025 | forty thousand |\n\
            On the other hand, the cost of a basic defense has dropped by half, and two factor authentication now costs almost nothing.\n\n\
            ```\nnot read aloud\n```\n\n\
            Thank you, and I am happy to take your questions.\n";
        let shown = [
            (1, "Good morning everyone"),
            (2, "Last year our team"),
            (3, "Year"),
            (4, "On the other hand"),
            (6, "Thank you"),
        ];
        let (_disk, dir) = isolated();
        let doc = dir.join("copione.md");
        std::fs::write(&doc, md).unwrap();
        let mut h = window();
        drop_file(&mut h, &doc);
        let read: Vec<usize> = std::iter::once(0)
            .chain(shown.iter().map(|(u, _)| *u))
            .collect();
        for seed in 0..5 {
            let followed_at_end = units_followed(md, &read, seed);
            for ((unit, start), heard) in shown.iter().zip(&followed_at_end[1..]) {
                assert_eq!(
                    *heard,
                    Some(*unit),
                    "seme {seed}: finito di leggere {start:?}"
                );
                h.state().voice.hear(*unit);
                h.run();
                let (text, rect) = followed(&h).expect("nessuna barra blu");
                assert!(
                    text.starts_with(start),
                    "seme {seed}: evidenziato {text:?} invece di {start:?}"
                );
                assert!(
                    rect.top() >= 36.0 && rect.bottom() <= 712.0,
                    "seme {seed}: fuori vista {rect:?}"
                );
            }
        }
    }

    #[test]
    fn voice_script_numbers_paragraphs_like_the_window() {
        for doc in [
            "%% Slide 1 %%\n\nHello and welcome everyone.\n\nToday we talk about field reports.\n\n%% Slide 2 %%\n\nThe new app turns a voice note into a structured report.\n",
            "# Titolo\n\nPrimo paragrafo\nsu due righe.\n\n- punto uno\n- punto due\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n%% Nota %%\nDopo la nota.\n\n```\ncodice\n\naltro codice\n```\n\nFine.\n",
            "Uno\r\ndue\r\n\r\n%% n %%\r\ntre\r\n",
            "a\n   \nb\n\t\nc",
            "",
        ] {
            assert_eq!(units_heard(doc), units_as_shown(doc), "{doc:?}");
        }
    }

    #[test]
    fn voice_script_numbers_glued_tables_and_fenced_notes_like_the_window() {
        for doc in [
            "intro\n| a | b |\n|---|---|\n| 1 | 2 |\ncoda\n",
            "```\n%% non una nota %%\n```\n",
        ] {
            assert_eq!(units_heard(doc), units_as_shown(doc), "{doc:?}");
        }
    }
}
