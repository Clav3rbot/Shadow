use crate::store;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE};

const URL: &str = "https://chatgpt.com";

// Il CSS cambierebbe il puntatore (I-beam, mano) e il cambio si vede in condivisione.
const ARROW_CURSOR_JS: &str = r#"(() => {
  const style = document.createElement('style');
  style.textContent = '*, *::before, *::after { cursor: default !important; }';
  const add = () => (document.head || document.documentElement).appendChild(style);
  if (document.documentElement) add();
  else document.addEventListener('DOMContentLoaded', add);
})();"#;

// I nomi compaiono solo dopo il permesso al microfono; mai ripiegare sul predefinito, che e' la voce dell'utente.
const AUDIO_DEVICES_JS: &str = r#"(() => {
  const md = navigator.mediaDevices;
  if (!md) return;
  const MIC = __MIC__, SPEAKER = __SPEAKER__;
  const find = async (kind, name) =>
    (await md.enumerateDevices()).find(d => d.kind === kind && d.label.includes(name));
  const getUserMedia = md.getUserMedia.bind(md);
  md.getUserMedia = async (c) => {
    if (!c || !c.audio || !MIC) return getUserMedia(c);
    let dev = await find('audioinput', MIC);
    if (!dev) {
      (await getUserMedia({ audio: true })).getTracks().forEach(t => t.stop());
      dev = await find('audioinput', MIC);
    }
    if (!dev) throw new DOMException('Microfono "' + MIC + '" non trovato', 'NotFoundError');
    const audio = typeof c.audio === 'object' ? c.audio : {};
    return getUserMedia({ ...c, audio: { ...audio, deviceId: { exact: dev.deviceId } } });
  };
  const sink = async (target) => {
    if (!SPEAKER) return;
    const dev = await find('audiooutput', SPEAKER).catch(() => null);
    if (dev && target.setSinkId && target.sinkId !== dev.deviceId) {
      await target.setSinkId(dev.deviceId).catch(() => {});
    }
  };
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () {
    return sink(this).then(() => play.call(this));
  };
  if (window.AudioContext) {
    const AC = window.AudioContext;
    window.AudioContext = class extends AC {
      constructor(...args) { super(...args); sink(this); }
    };
  }
})();"#;

// Finestra propria, non un browser esterno: l'affinity si imposta solo sulle finestre del proprio processo.
pub fn toggle(hidden: bool, mic: &str, speaker: &str) -> Result<(), String> {
    use std::cell::RefCell;
    use std::num::NonZeroIsize;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, IDC_ARROW, IsWindowVisible, LoadCursorW,
        RegisterClassExW, SW_HIDE, SW_SHOW, SetCursor, SetForegroundWindow, ShowWindow, WM_CLOSE,
        WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::w;
    use wry::raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
    };

    thread_local! {
        static BROWSER: RefCell<Option<(HWND, wry::WebView)>> = const { RefCell::new(None) };
    }

    if let Some(h) = BROWSER.with_borrow(|b| b.as_ref().map(|(h, _)| *h)) {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_HIDE);
            } else {
                let _ = ShowWindow(h, SW_SHOW);
                let _ = SetForegroundWindow(h);
            }
        }
        return Ok(());
    }

    unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_CLOSE => {
                    let _ = ShowWindow(h, SW_HIDE);
                    LRESULT(0)
                }
                // Freccia anche sui bordi: le frecce di ridimensionamento si vedono in condivisione.
                WM_SETCURSOR => {
                    SetCursor(LoadCursorW(None, IDC_ARROW).ok());
                    LRESULT(1)
                }
                _ => DefWindowProcW(h, msg, w, l),
            }
        }
    }

    struct Parent(HWND);
    impl HasWindowHandle for Parent {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let h = NonZeroIsize::new(self.0.0 as isize).ok_or(HandleError::Unavailable)?;
            let raw = RawWindowHandle::Win32(Win32WindowHandle::new(h));
            Ok(unsafe { WindowHandle::borrow_raw(raw) })
        }
    }

    let h = unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("ShadowBrowser"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("ShadowBrowser"),
            w!("ChatGPT"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            560,
            820,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?
    };
    unsafe {
        use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
        let dark = windows::core::BOOL::from(true);
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as _,
            size_of::<windows::core::BOOL>() as u32,
        );
    }
    // Prima di mostrarla: neanche un frame deve finire nella condivisione.
    if hidden {
        unsafe {
            let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        }
    }

    let data = store::path(store::WEBVIEW);
    let mut context = wry::WebContext::new(data);
    // {:?} di Rust vale in JS per nomi normali; un nome con caratteri di controllo andrebbe escapato come JSON.
    let devices = AUDIO_DEVICES_JS
        .replace("__MIC__", &format!("{mic:?}"))
        .replace("__SPEAKER__", &format!("{speaker:?}"));
    let webview = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_initialization_script(devices)
        .with_initialization_script(ARROW_CURSOR_JS)
        .with_url(URL)
        .build(&Parent(h))
        .map_err(|e| format!("WebView2 non disponibile: {e}"))?;
    unsafe {
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
    }
    BROWSER.set(Some((h, webview)));
    Ok(())
}
