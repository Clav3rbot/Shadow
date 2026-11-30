use crate::theme::Mode;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const LAST_FILE: &str = "last.txt";
pub const UNITS: &str = "paragrafi.txt";
pub const WINDOW: &str = "finestra.txt";
pub const OPTIONS: &str = "opzioni.txt";
pub const VOICE_SCRIPT: &str = "segui_voce.py";
pub const VOICE_LOG: &str = "voce.log";
pub const WEBVIEW: &str = "webview";

pub fn path(name: &str) -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("APPDATA")?)
            .join("shadow")
            .join(name),
    )
}

pub fn write(name: &str, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    let path = path(name).ok_or(std::io::ErrorKind::NotFound)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, contents)
}

fn read(name: &str) -> Option<String> {
    std::fs::read_to_string(path(name)?).ok()
}

// Per segui_voce.py: il percorso del copione, poi le sue unita' come le numera Shadow, separate da una riga vuota.
pub fn units_text(doc: &Path, units: &[String]) -> String {
    let mut text = format!("{}\n", doc.to_string_lossy());
    for unit in units {
        text.push('\n');
        text.push_str(unit);
    }
    text
}

pub fn remember_document(doc: &Path, units: &[String]) {
    let _ = write(LAST_FILE, doc.to_string_lossy().as_bytes());
    // Scritto a parte e poi rinominato: lo script lo rilegge di continuo e non deve trovarlo a meta'.
    let text = units_text(doc, units);
    let tmp = format!("{UNITS}.tmp");
    let renamed = write(&tmp, &text).is_ok()
        && path(&tmp)
            .zip(path(UNITS))
            .is_some_and(|(from, to)| std::fs::rename(from, to).is_ok());
    // La rinomina fallisce se in quell'istante lo script ha il file aperto.
    if !renamed {
        let _ = write(UNITS, text);
    }
}

pub fn recall_last_file() -> Option<PathBuf> {
    let path = PathBuf::from(read(LAST_FILE)?.trim());
    path.is_file().then_some(path)
}

pub fn save_window(state: [f32; 4]) {
    let _ = write(
        WINDOW,
        format!("{} {} {} {}", state[0], state[1], state[2], state[3]),
    );
}

pub fn recall_window() -> Option<[f32; 4]> {
    let v: Vec<f32> = read(WINDOW)?
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
}

fn recall_options() -> HashMap<String, String> {
    read(OPTIONS)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub mode: Mode,
    pub opacity: f32,
    pub zoom: f32,
    pub voice_mic: String,
    pub voice_model: String,
    pub gpt_mic: String,
    pub gpt_speaker: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            opacity: 0.95,
            zoom: 1.2,
            voice_mic: String::new(),
            voice_model: "small.en".into(),
            gpt_mic: "Voicemeeter Out B2".into(),
            gpt_speaker: "Voicemeeter AUX Input".into(),
        }
    }
}

impl Options {
    pub fn recall() -> Self {
        Self::from_saved(&recall_options(), |var| std::env::var(var).ok())
    }

    // La variabile d'ambiente vince sul file; un valore che non si legge fa tornare al predefinito.
    fn from_saved(saved: &HashMap<String, String>, env: impl Fn(&str) -> Option<String>) -> Self {
        let d = Self::default();
        let saved = |key: &str| saved.get(key).cloned();
        let pick = |var: &str, key: &str| env(var).or_else(|| saved(key));
        Self {
            mode: pick("SHADOW_THEME", "tema").map_or(d.mode, |v| Mode::parse(&v)),
            opacity: pick("SHADOW_OPACITY", "sfondo")
                .and_then(|v| v.parse().ok())
                .unwrap_or(d.opacity),
            zoom: pick("SHADOW_ZOOM", "zoom")
                .and_then(|v| v.parse().ok())
                .unwrap_or(d.zoom),
            voice_mic: saved("voce_microfono").unwrap_or(d.voice_mic),
            voice_model: saved("voce_modello").unwrap_or(d.voice_model),
            gpt_mic: pick("SHADOW_MIC", "gpt_microfono").unwrap_or(d.gpt_mic),
            gpt_speaker: pick("SHADOW_SPEAKER", "gpt_uscita").unwrap_or(d.gpt_speaker),
        }
    }

    pub fn to_text(&self) -> String {
        format!(
            "tema={}\nsfondo={}\nzoom={}\nvoce_microfono={}\nvoce_modello={}\ngpt_microfono={}\ngpt_uscita={}\n",
            self.mode.label(),
            self.opacity,
            self.zoom,
            self.voice_mic,
            self.voice_model,
            self.gpt_mic,
            self.gpt_speaker
        )
    }

    pub fn save(&self) {
        let _ = write(OPTIONS, self.to_text());
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    static DISK: Mutex<()> = Mutex::new(());

    // Chi tocca %APPDATA%\shadow o la finestra passa da qui: mai i file veri, un test alla volta.
    pub fn isolated() -> (MutexGuard<'static, ()>, PathBuf) {
        let guard = DISK.lock().unwrap_or_else(|e| e.into_inner());
        let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-appdata"));
        unsafe { std::env::set_var("APPDATA", &root) };
        let dir = root.join("shadow");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (guard, dir)
    }

    #[test]
    fn only_store_knows_where_the_files_are() {
        for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|n| n != "store.rs") {
                let code = std::fs::read_to_string(&path).unwrap();
                assert!(
                    !code.contains("\"APPDATA\""),
                    "{} legge APPDATA: usa store::path",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn saved_state_files_keep_their_names_and_format() {
        let (_disk, dir) = isolated();
        assert_eq!(path(LAST_FILE), Some(dir.join("last.txt")));
        assert_eq!(path(WINDOW), Some(dir.join("finestra.txt")));
        assert_eq!(path(OPTIONS), Some(dir.join("opzioni.txt")));
        assert_eq!(path(UNITS), Some(dir.join("paragrafi.txt")));
        assert_eq!(path(VOICE_SCRIPT), Some(dir.join("segui_voce.py")));
        assert_eq!(path(VOICE_LOG), Some(dir.join("voce.log")));
        assert_eq!(path(WEBVIEW), Some(dir.join("webview")));

        std::fs::write(dir.join("finestra.txt"), "10 20.5 300 400").unwrap();
        assert_eq!(recall_window(), Some([10.0, 20.5, 300.0, 400.0]));
        std::fs::write(dir.join("finestra.txt"), "10 20 300").unwrap();
        assert_eq!(recall_window(), None);

        std::fs::write(
            dir.join("opzioni.txt"),
            "tema = Chiaro\nsenza uguale\nzoom=1.5\nvoce_microfono=Mic = USB\n",
        )
        .unwrap();
        let saved = recall_options();
        assert_eq!(saved.len(), 3);
        assert_eq!(saved["tema"], "Chiaro");
        assert_eq!(saved["zoom"], "1.5");
        assert_eq!(saved["voce_microfono"], "Mic = USB");

        let doc = dir.join("copione.md");
        std::fs::write(&doc, "x").unwrap();
        remember_document(&doc, &["Uno\ndue\n".into(), "| a |\n|---|\n".into()]);
        assert_eq!(
            std::fs::read_to_string(dir.join("last.txt")).unwrap(),
            doc.to_string_lossy()
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("paragrafi.txt")).unwrap(),
            format!("{}\n\nUno\ndue\n\n| a |\n|---|\n", doc.to_string_lossy())
        );
        remember_document(&doc, &["Tre\n".into()]);
        assert_eq!(
            std::fs::read_to_string(dir.join("paragrafi.txt")).unwrap(),
            format!("{}\n\nTre\n", doc.to_string_lossy())
        );
        assert!(!dir.join("paragrafi.txt.tmp").exists());
        assert_eq!(recall_last_file(), Some(doc.clone()));
        std::fs::remove_file(&doc).unwrap();
        assert_eq!(recall_last_file(), None);

        let options = Options {
            mode: Mode::Light,
            opacity: 0.95,
            zoom: 1.2,
            voice_mic: String::new(),
            voice_model: "small.en".into(),
            gpt_mic: "Voicemeeter Out B2".into(),
            gpt_speaker: "Voicemeeter AUX Input".into(),
        };
        assert_eq!(
            options.to_text(),
            "tema=Chiaro\nsfondo=0.95\nzoom=1.2\nvoce_microfono=\nvoce_modello=small.en\ngpt_microfono=Voicemeeter Out B2\ngpt_uscita=Voicemeeter AUX Input\n"
        );
    }

    #[test]
    fn window_and_options_are_saved_and_recalled() {
        let (_disk, dir) = isolated();
        std::fs::remove_dir_all(&dir).unwrap();
        save_window([10.0, 20.5, 300.0, 400.0]);
        assert_eq!(
            std::fs::read_to_string(dir.join("finestra.txt")).unwrap(),
            "10 20.5 300 400"
        );
        assert_eq!(recall_window(), Some([10.0, 20.5, 300.0, 400.0]));

        let options = Options {
            mode: Mode::Dark,
            opacity: 0.5,
            voice_mic: "Mic = USB".into(),
            ..Default::default()
        };
        options.save();
        assert_eq!(Options::from_saved(&recall_options(), |_| None), options);
    }

    #[test]
    fn options_at_start_come_from_environment_then_file_then_defaults() {
        let none = |_: &str| None;
        assert_eq!(
            Options::from_saved(&HashMap::new(), none),
            Options {
                mode: Mode::Auto,
                opacity: 0.95,
                zoom: 1.2,
                voice_mic: String::new(),
                voice_model: "small.en".into(),
                gpt_mic: "Voicemeeter Out B2".into(),
                gpt_speaker: "Voicemeeter AUX Input".into(),
            }
        );

        let saved: HashMap<String, String> = [
            ("tema", "Chiaro"),
            ("sfondo", "0.5"),
            ("zoom", "1.5"),
            ("voce_microfono", "USB"),
            ("voce_modello", "medium"),
            ("gpt_microfono", "Mic"),
            ("gpt_uscita", "Casse"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        let from_file = Options::from_saved(&saved, none);
        assert_eq!(
            from_file,
            Options {
                mode: Mode::Light,
                opacity: 0.5,
                zoom: 1.5,
                voice_mic: "USB".into(),
                voice_model: "medium".into(),
                gpt_mic: "Mic".into(),
                gpt_speaker: "Casse".into(),
            }
        );

        let env = |var: &str| {
            let value = match var {
                "SHADOW_THEME" => "dark",
                "SHADOW_OPACITY" => "0.3",
                "SHADOW_ZOOM" => "tanto",
                "SHADOW_MIC" => "Mic env",
                "SHADOW_SPEAKER" => "Casse env",
                _ => return None,
            };
            Some(value.to_owned())
        };
        assert_eq!(
            Options::from_saved(&saved, env),
            Options {
                mode: Mode::Dark,
                opacity: 0.3,
                zoom: 1.2,
                voice_mic: "USB".into(),
                voice_model: "medium".into(),
                gpt_mic: "Mic env".into(),
                gpt_speaker: "Casse env".into(),
            }
        );

        let theme = |value: &str| {
            let saved = HashMap::from([("tema".to_owned(), value.to_owned())]);
            Options::from_saved(&saved, none).mode
        };
        assert_eq!(theme("Scuro"), Mode::Dark);
        assert_eq!(theme("light"), Mode::Light);
        assert_eq!(theme("Auto"), Mode::Auto);
        assert_eq!(theme("chiaro"), Mode::Auto);
    }
}
