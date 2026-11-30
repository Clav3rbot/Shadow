use crate::store::{self, Options};
use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

// Lo script parla con la finestra solo con "unit N" su questa porta: la stessa di PORTA in segui_voce.py.
const PORT: u16 = 47123;
const SCRIPT: &str = include_str!("../segui_voce.py");
pub const HOTKEY: &str = "Ctrl+Alt+V";
const HOTKEY_KEY: char = 'V';
pub const MODELS: [&str; 5] = ["small.en", "medium.en", "small", "medium", "large-v3-turbo"];

const NONE: usize = usize::MAX;

struct Process(std::process::Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// Scritti dai thread in ascolto, letti dalla UI a ogni frame.
pub struct Voice {
    process: Option<Process>,
    pub error: String,
    heard: Arc<AtomicUsize>,
    pressed: Arc<AtomicBool>,
    followed: Option<usize>,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            process: None,
            error: String::new(),
            heard: Arc::new(AtomicUsize::new(NONE)),
            pressed: Arc::new(AtomicBool::new(false)),
            followed: None,
        }
    }
}

impl Voice {
    pub fn listen(&self, ctx: &egui::Context) {
        listen_script(ctx.clone(), self.heard.clone());
        listen_hotkey(ctx.clone(), self.pressed.clone());
        listen_mouse_button(ctx.clone(), self.pressed.clone());
    }

    pub fn is_on(&self) -> bool {
        self.process.is_some()
    }

    pub fn take_press(&self) -> bool {
        self.pressed.swap(false, Relaxed)
    }

    pub fn toggle(&mut self, options: &Options) {
        if self.process.take().is_some() {
            self.heard.store(NONE, Relaxed);
            self.followed = None;
            return;
        }
        match start(options) {
            Ok(child) => {
                self.process = Some(Process(child));
                self.error.clear();
            }
            Err(e) => self.error = e,
        }
    }

    pub fn check(&mut self) {
        if let Some(p) = &mut self.process
            && let Ok(Some(status)) = p.0.try_wait()
        {
            self.process = None;
            self.error = format!(
                "ascolto terminato ({status}): vedi %APPDATA%\\shadow\\{}",
                store::VOICE_LOG
            );
        }
    }

    // Da chiamare solo con il copione in vista: un paragrafo sentito mentre non c'era si raggiunge quando torna.
    pub fn follow(&mut self) -> (Option<usize>, bool) {
        let heard = self.heard.load(Relaxed);
        let new = heard != NONE && self.followed != Some(heard);
        if new {
            self.followed = Some(heard);
        }
        (self.followed, new)
    }

    #[cfg(test)]
    pub fn hear(&self, unit: usize) {
        self.heard.store(unit, Relaxed);
    }

    #[cfg(test)]
    pub fn adopt(&mut self, script: std::process::Child) {
        self.process = Some(Process(script));
    }
}

fn start(options: &Options) -> Result<std::process::Child, String> {
    let script = store::path(store::VOICE_SCRIPT).ok_or("APPDATA non definita")?;
    // Solo se cambiato: l'antivirus lega il permesso al microfono a questo file, e riscriverlo lo farebbe richiedere.
    if std::fs::read_to_string(&script).ok().as_deref() != Some(SCRIPT) {
        store::write(store::VOICE_SCRIPT, SCRIPT)
            .map_err(|e| format!("segui_voce.py non scritto: {e}"))?;
    }
    let mut cmd = std::process::Command::new("python");
    cmd.arg("-I").arg(&script);
    if !options.voice_mic.is_empty() {
        cmd.arg("--dispositivo").arg(&options.voice_mic);
    }
    if !options.voice_model.is_empty() {
        cmd.arg("--modello").arg(&options.voice_model);
    }
    if let Some(log) = store::path(store::VOICE_LOG)
        && let Ok(f) = std::fs::File::create(&log)
        && let Ok(f2) = f.try_clone()
    {
        cmd.stdout(f).stderr(f2);
    }
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW: una console comparirebbe nella condivisione dello schermo.
    cmd.creation_flags(0x0800_0000);
    cmd.spawn().map_err(|e| format!("python non avviato: {e}"))
}

fn parse_unit(msg: &[u8]) -> Option<usize> {
    let msg = std::str::from_utf8(msg).unwrap_or("");
    msg.strip_prefix("unit ")
        .and_then(|v| v.trim().parse().ok())
}

fn listen_script(ctx: egui::Context, heard: Arc<AtomicUsize>) {
    std::thread::spawn(move || {
        let Ok(sock) = std::net::UdpSocket::bind(("127.0.0.1", PORT)) else {
            return;
        };
        let mut buf = [0u8; 64];
        while let Ok(n) = sock.recv(&mut buf) {
            if let Some(k) = parse_unit(&buf[..n]) {
                heard.store(k, Relaxed);
                ctx.request_repaint();
            }
        }
    });
}

fn press(pressed: &AtomicBool, ctx: &egui::Context) {
    pressed.store(true, Relaxed);
    ctx.request_repaint();
}

fn listen_hotkey(ctx: egui::Context, pressed: Arc<AtomicBool>) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};
    std::thread::spawn(move || unsafe {
        // Senza finestra il messaggio arriva alla coda di questo thread, che deve restare vivo a pomparla.
        if RegisterHotKey(
            None,
            1,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            HOTKEY_KEY as u32,
        )
        .is_err()
        {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                press(&pressed, &ctx);
            }
        }
    });
}

// Tasto DPI del G502: G HUB lo manda come pacchetto HID++, non come clic; un altro mouse va risondato.
fn listen_mouse_button(ctx: egui::Context, pressed: Arc<AtomicBool>) {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK,
        RIDEV_PAGEONLY, RIM_TYPEHID, RegisterRawInputDevices,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
        RegisterClassExW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT, WNDCLASSEXW,
    };
    use windows::core::w;

    unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, msg, w, l) }
    }
    std::thread::spawn(move || unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: w!("ShadowMouse"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        let Ok(h) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("ShadowMouse"),
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        // INPUTSINK: i pacchetti arrivano anche quando in primo piano c'e' un'altra finestra.
        let pages = [0xFF00u16, 0xFF43].map(|page| RAWINPUTDEVICE {
            usUsagePage: page,
            usUsage: 0,
            dwFlags: RIDEV_PAGEONLY | RIDEV_INPUTSINK,
            hwndTarget: h,
        });
        if RegisterRawInputDevices(&pages, size_of::<RAWINPUTDEVICE>() as u32).is_err() {
            return;
        }
        let header = size_of::<RAWINPUTHEADER>();
        let (mut held, mut buf, mut msg) = (false, [0u8; 512], MSG::default());
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_INPUT {
                let mut size = buf.len() as u32;
                let n = GetRawInputData(
                    HRAWINPUT(msg.lParam.0 as _),
                    RID_INPUT,
                    Some(buf.as_mut_ptr().cast()),
                    &mut size,
                    header as u32,
                ) as usize;
                if n >= header + 8 && n <= buf.len() && buf[0..4] == RIM_TYPEHID.0.to_le_bytes() {
                    let len =
                        u32::from_le_bytes(buf[header..header + 4].try_into().unwrap()) as usize;
                    let data = &buf[header + 8..(header + 8 + len).min(n)];
                    if let [0x11, _, 0x0F, 0x00, _, bits, ..] = *data {
                        let down = bits & 0x20 != 0;
                        if down && !held {
                            press(&pressed, &ctx);
                        }
                        held = down;
                    }
                }
            }
            DispatchMessageW(&msg);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_messages_name_the_unit() {
        assert_eq!(parse_unit(b"unit 0"), Some(0));
        assert_eq!(parse_unit(b"unit 12\n"), Some(12));
        assert_eq!(parse_unit(b"unit x"), None);
        assert_eq!(parse_unit(b"units 3"), None);
        assert_eq!(parse_unit(b"Unit 3"), None);
        assert_eq!(parse_unit(&[0xff, 0xfe]), None);
    }

    #[test]
    fn script_and_window_agree_on_port_message_arguments_and_model() {
        assert!(
            SCRIPT
                .lines()
                .any(|l| l.trim() == format!("PORTA = {PORT}"))
        );
        assert!(SCRIPT.contains(r#"sock.sendto(f"unit {k}".encode(), ("127.0.0.1", PORTA))"#));
        assert!(SCRIPT.contains(&format!(r#" / "shadow" / "{}""#, store::UNITS)));
        for arg in ["--dispositivo", "--modello"] {
            assert!(
                SCRIPT.contains(&format!("ap.add_argument(\"{arg}\"")),
                "{arg}"
            );
        }
        let model = Options::default().voice_model;
        assert!(MODELS.contains(&model.as_str()));
        assert!(SCRIPT.contains(&format!(
            "ap.add_argument(\"--modello\", default=\"{model}\")"
        )));
    }

    #[test]
    fn the_shortcut_text_names_the_registered_keys() {
        assert_eq!(HOTKEY, format!("Ctrl+Alt+{HOTKEY_KEY}"));
    }

    #[test]
    fn the_script_follows_realistic_readings() {
        let out = std::process::Command::new("python")
            .args([
                "-I",
                concat!(env!("CARGO_MANIFEST_DIR"), "/test_segui_voce.py"),
            ])
            .output()
            .expect("python non avviato");
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn the_window_scrolls_only_when_the_heard_unit_changes() {
        let mut voice = Voice::default();
        assert_eq!(voice.follow(), (None, false));
        voice.hear(3);
        assert_eq!(voice.follow(), (Some(3), true));
        assert_eq!(voice.follow(), (Some(3), false));
        voice.hear(4);
        assert_eq!(voice.follow(), (Some(4), true));
    }
}
