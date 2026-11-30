use crate::theme::{ACCENT, gray};
use eframe::egui;
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::ops::Range;

// Le tabelle le impagina table_ui: l'egui::Grid di egui_commonmark non stringe le colonne ed esce dal bordo.
pub enum Block {
    Md { text: String, units: Range<usize> },
    Table { rows: Vec<Vec<String>>, unit: usize },
    Note(String),
}

// Le unita' sono cio' che la voce numera: i paragrafi del testo e le tabelle intere, non le note.
#[derive(Default)]
pub struct Doc {
    pub text: String,
    pub blocks: Vec<Block>,
    pub units: Vec<String>,
    cache: CommonMarkCache,
}

fn is_table_rule(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('|')
        && line.contains('-')
        && line
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn is_table_row(line: &str) -> bool {
    line.trim_start().starts_with('|')
}

fn split_cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').unwrap_or(line);

    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut escaped = false;
    for c in line.chars() {
        match c {
            '\\' if !escaped => escaped = true,
            '|' if !escaped => cells.push(std::mem::take(&mut cell)),
            _ => {
                if escaped && c != '|' {
                    cell.push('\\');
                }
                escaped = false;
                cell.push(c);
            }
        }
    }
    cells.push(cell);
    cells.iter().map(|c| c.trim().to_owned()).collect()
}

fn split_units(md: &str) -> Vec<String> {
    let mut units = Vec::new();
    let mut cur = String::new();
    for line in md.lines() {
        if !line.trim().is_empty() {
            cur.push_str(line);
            cur.push('\n');
        } else if !cur.is_empty() {
            units.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        units.push(cur);
    }
    units
}

impl Doc {
    pub fn parse(text: &str) -> Self {
        let mut doc = Self {
            text: text.to_owned(),
            ..Default::default()
        };
        let lines: Vec<&str> = text.lines().collect();
        let mut md = String::new();
        let mut i = 0;
        let mut fenced = false;
        while i < lines.len() {
            let trimmed = lines[i].trim_start();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                fenced = !fenced;
            }
            let note = trimmed.trim_end();
            if !fenced && note.len() > 4 && note.starts_with("%%") && note.ends_with("%%") {
                doc.push_text(std::mem::take(&mut md));
                doc.blocks
                    .push(Block::Note(note[2..note.len() - 2].trim().to_owned()));
                i += 1;
                continue;
            }
            let is_table = !fenced
                && is_table_row(lines[i])
                && lines.get(i + 1).is_some_and(|l| is_table_rule(l));
            if !is_table {
                md.push_str(lines[i]);
                md.push('\n');
                i += 1;
                continue;
            }
            doc.push_text(std::mem::take(&mut md));
            let start = i;
            i += 2;
            while i < lines.len() && is_table_row(lines[i]) {
                i += 1;
            }
            doc.push_table(&lines[start..i]);
        }
        doc.push_text(md);
        doc
    }

    fn push_text(&mut self, md: String) {
        if md.trim().is_empty() {
            return;
        }
        let start = self.units.len();
        self.units.extend(split_units(&md));
        self.blocks.push(Block::Md {
            text: md,
            units: start..self.units.len(),
        });
    }

    // La riga di separazione non diventa una riga della tabella, ma resta nel testo dell'unita'.
    fn push_table(&mut self, lines: &[&str]) {
        let rows = lines
            .iter()
            .enumerate()
            .filter(|&(n, _)| n != 1)
            .map(|(_, l)| split_cells(l))
            .collect();
        self.blocks.push(Block::Table {
            rows,
            unit: self.units.len(),
        });
        self.units
            .push(lines.iter().map(|l| format!("{l}\n")).collect());
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        dark: bool,
        followed: Option<usize>,
        scroll: bool,
    ) {
        let gray = gray(dark);
        for (i, block) in self.blocks.iter().enumerate() {
            match block {
                // Con la voce attiva ogni paragrafo e' un widget a se', per poterlo raggiungere.
                Block::Md { text, units } => match followed {
                    Some(cur) => {
                        for (j, unit) in units.clone().enumerate() {
                            let r = ui.push_id((i, j), |ui| {
                                if unit < cur {
                                    ui.visuals_mut().override_text_color = Some(gray);
                                }
                                CommonMarkViewer::new().show(
                                    ui,
                                    &mut self.cache,
                                    &self.units[unit],
                                );
                            });
                            if unit == cur {
                                mark_followed(ui, r.response.rect, scroll);
                            }
                            // Diviso in paragrafi, il testo perde lo spazio fra l'uno e l'altro.
                            ui.add_space(10.0);
                        }
                    }
                    None => {
                        ui.push_id(i, |ui| {
                            CommonMarkViewer::new().show(ui, &mut self.cache, text);
                        });
                    }
                },
                Block::Table { rows, unit } => {
                    let r = ui.scope(|ui| {
                        if followed.is_some_and(|cur| *unit < cur) {
                            ui.visuals_mut().override_text_color = Some(gray);
                        }
                        table_ui(ui, &mut self.cache, rows, width, i);
                    });
                    if followed == Some(*unit) {
                        mark_followed(ui, r.response.rect, scroll);
                    }
                }
                Block::Note(text) => {
                    if i > 0 {
                        ui.add_space(16.0);
                    }
                    let body = ui.style().text_styles[&egui::TextStyle::Body].size;
                    ui.label(egui::RichText::new(text).size(body * 0.85).color(gray));
                }
            }
        }
    }
}

fn mark_followed(ui: &mut egui::Ui, rect: egui::Rect, scroll: bool) {
    let mark = egui::Rect::from_min_max(
        egui::pos2(rect.left() - 11.0, rect.top()),
        egui::pos2(rect.left() - 8.0, rect.bottom()),
    );
    ui.painter().rect_filled(mark, 2.0, ACCENT);
    if scroll {
        // Margine sopra: resta visibile la fine della frase prima.
        ui.scroll_to_rect(rect.expand2(egui::vec2(0.0, 40.0)), Some(egui::Align::TOP));
    }
}

fn col_widths(rows: &[Vec<String>], cols: usize, total: f32) -> Vec<f32> {
    let mut weights = vec![1.0f32; cols];
    for (c, w) in weights.iter_mut().enumerate() {
        // Smorzata: testi tre volte piu' lunghi meritano piu' spazio, non tre volte tanto.
        let longest = rows
            .iter()
            .filter_map(|r| r.get(c))
            .map(|cell| cell.chars().count())
            .max()
            .unwrap_or(1)
            .max(1) as f32;
        *w = longest.sqrt();
    }
    let sum: f32 = weights.iter().sum();
    weights.iter().map(|w| total * w / sum).collect()
}

fn table_ui(
    ui: &mut egui::Ui,
    cache: &mut CommonMarkCache,
    rows: &[Vec<String>],
    width: f32,
    id: usize,
) {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let gap = ui.spacing().item_spacing.x;
    let frame = egui::Frame::group(ui.style());
    let inner = width - frame.total_margin().sum().x - gap * (cols as f32 - 1.0);
    let widths = col_widths(rows, cols, inner.max(cols as f32 * 24.0));
    let stripe = ui.visuals().faint_bg_color;
    let row_width: f32 = widths.iter().sum::<f32>() + gap * (cols as f32 - 1.0);

    frame.show(ui, |ui| {
        ui.set_width(width - frame.total_margin().sum().x);
        for (r, row) in rows.iter().enumerate() {
            let fill = if r % 2 == 1 {
                stripe
            } else {
                egui::Color32::TRANSPARENT
            };
            egui::Frame::new()
                .fill(fill)
                .inner_margin(egui::Margin::symmetric(0, 3))
                .show(ui, |ui| {
                    // Senza, le righe zebrate finiscono col testo e il bordo destro va a zig-zag.
                    ui.set_min_width(row_width);
                    ui.horizontal_top(|ui| {
                        for (c, w) in widths.iter().enumerate() {
                            let cell = row.get(c).map(String::as_str).unwrap_or("");
                            let cell = if r == 0 && !cell.is_empty() {
                                format!("**{cell}**")
                            } else {
                                cell.to_owned()
                            };
                            ui.allocate_ui(egui::vec2(*w, 0.0), |ui| {
                                // Senza, la cella e' larga quanto il suo testo e le colonne non si allineano.
                                ui.set_min_width(*w);
                                ui.push_id((id, r, c), |ui| {
                                    CommonMarkViewer::new().show(ui, cache, &cell);
                                });
                            });
                        }
                    });
                });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(text: &str) -> Vec<Block> {
        Doc::parse(text).blocks
    }

    #[test]
    fn units_are_paragraphs() {
        assert_eq!(
            split_units("\na\nb\n\n\nc\n"),
            vec!["a\nb\n".to_owned(), "c\n".to_owned()]
        );
        assert!(split_units("\n \n").is_empty());
    }

    #[test]
    fn obsidian_comments_become_notes() {
        let blocks = blocks("%% 3 · Team %%\ntesto\n\n```\n%% codice %%\n```\n");
        assert!(matches!(&blocks[0], Block::Note(t) if t == "3 · Team"));
        assert!(
            matches!(&blocks[1], Block::Md { text: t, .. } if t.contains("testo") && t.contains("%% codice %%"))
        );
        assert_eq!(blocks.len(), 2);
    }

    #[test]
    fn tables_are_split_out_of_the_text() {
        let md = "intro\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\ncoda\n";
        let blocks = blocks(md);
        assert_eq!(blocks.len(), 3);
        assert!(matches!(&blocks[0], Block::Md { text: t, .. } if t.contains("intro")));
        let Block::Table { rows, .. } = &blocks[1] else {
            panic!("il blocco centrale deve essere la tabella")
        };
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], vec!["1".to_owned(), "2".to_owned()]);
        assert!(matches!(&blocks[2], Block::Md { text: t, .. } if t.contains("coda")));

        let fenced = "```\n| a | b |\n|---|---|\n```\n";
        assert!(matches!(
            self::blocks(fenced).as_slice(),
            [Block::Md { .. }]
        ));
    }

    #[test]
    fn escaped_pipes_stay_inside_the_cell() {
        assert_eq!(
            split_cells(r"| a \| b | c |"),
            vec!["a | b".to_owned(), "c".to_owned()]
        );
    }

    #[test]
    fn table_lines_are_recognised() {
        assert!(is_table_rule("|---|:---:|"));
        assert!(is_table_rule("  | --- | --- |"));
        assert!(!is_table_rule("|   |"));
        assert!(!is_table_rule("---|---"));
        assert!(!is_table_rule("| a |"));
        assert!(is_table_row("  | a"));
        assert!(!is_table_row("a | b"));
    }

    #[test]
    fn cells_split_on_unescaped_pipes() {
        assert_eq!(split_cells("a | b"), ["a", "b"]);
        assert_eq!(split_cells("| a || c |"), ["a", "", "c"]);
        assert_eq!(split_cells(r"| C:\dir | x |"), [r"C:\dir", "x"]);
    }

    #[test]
    fn blocks_follow_tables_notes_and_fences() {
        let kinds = |text: &str| -> Vec<String> {
            blocks(text)
                .iter()
                .map(|b| match b {
                    Block::Md { text: t, .. } => format!("md:{}", t.trim()),
                    Block::Table { rows, .. } => format!("tabella:{}", rows.len()),
                    Block::Note(t) => format!("nota:{t}"),
                })
                .collect()
        };
        assert_eq!(
            kinds("intro\n| a | b |\n|---|---|\n| 1 | 2 |\ncoda\n"),
            ["md:intro", "tabella:2", "md:coda"]
        );
        assert_eq!(
            kinds("| a | b |\nnon una regola\n"),
            ["md:| a | b |\nnon una regola"]
        );
        assert_eq!(kinds("%%%%\n"), ["md:%%%%"]);
        assert_eq!(kinds("  %% nota %%  \n"), ["nota:nota"]);
        assert_eq!(
            kinds("~~~\n%% codice %%\n~~~\n"),
            ["md:~~~\n%% codice %%\n~~~"]
        );
        assert_eq!(kinds("\n\n%% n %%\n\n"), ["nota:n"]);
        assert_eq!(kinds("| a |\n|---|\n| 1 |\n| 2 |"), ["tabella:3"]);
    }

    #[test]
    fn units_are_paragraphs_and_whole_tables_without_notes() {
        let doc = Doc::parse(
            "%% Slide 1 %%\n\nHello and welcome everyone.\n\nToday we talk about field reports.\n\n%% Slide 2 %%\n\nThe new app turns a voice note into a structured report.\n",
        );
        assert_eq!(
            doc.units.iter().map(|u| u.trim_end()).collect::<Vec<_>>(),
            [
                "Hello and welcome everyone.",
                "Today we talk about field reports.",
                "The new app turns a voice note into a structured report."
            ]
        );
        let doc =
            Doc::parse("intro\n| a | b |\n|---|---|\n| 1 | 2 |\ncoda\n\n```\n%% codice %%\n```\n");
        assert_eq!(
            doc.units,
            [
                "intro\n",
                "| a | b |\n|---|---|\n| 1 | 2 |\n",
                "coda\n",
                "```\n%% codice %%\n```\n"
            ]
        );
        assert!(matches!(&doc.blocks[1], Block::Table { unit: 1, .. }));
        assert!(matches!(&doc.blocks[2], Block::Md { units, .. } if *units == (2..4)));
    }

    #[test]
    fn column_widths_grow_with_the_square_root_of_the_text() {
        let rows = |r: &[&[&str]]| -> Vec<Vec<String>> {
            r.iter()
                .map(|row| row.iter().map(|c| c.to_string()).collect())
                .collect()
        };
        assert_eq!(
            col_widths(&rows(&[&["a", "bbbbbbbbb"]]), 2, 40.0),
            [10.0, 30.0]
        );
        assert_eq!(
            col_widths(&rows(&[&["abcd"], &["ab", "x"]]), 2, 30.0),
            [20.0, 10.0]
        );
        assert_eq!(col_widths(&rows(&[&["", ""]]), 2, 10.0), [5.0, 5.0]);
    }
}
