use eframe::egui;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, SetWindowDisplayAffinity, SetWindowLongPtrW,
    WDA_EXCLUDEFROMCAPTURE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
};

// Solo se esclusa dalla cattura la finestra e' invisibile al DC: dentro i bordi si legge lo sfondo, non se stessa.
pub fn backdrop(hidden: bool) -> Option<(f32, f32)> {
    use windows::Win32::Graphics::Gdi::{CLR_INVALID, GetDC, GetPixel, ReleaseDC};

    let points = sample_points(window_rect(hwnd()?)?, hidden)?;
    unsafe {
        let dc = GetDC(None);
        if dc.is_invalid() {
            return None;
        }
        let mut lumas = Vec::with_capacity(points.len());
        for (x, y) in points {
            let c = GetPixel(dc, x, y);
            if c.0 == CLR_INVALID {
                continue;
            }
            lumas.push(luma(c.0));
        }
        ReleaseDC(None, dc);
        median_and_spread(lumas)
    }
}

fn sample_points(r: RECT, hidden: bool) -> Option<Vec<(i32, i32)>> {
    let (w, ht) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || ht <= 0 {
        return None;
    }

    let mut points = Vec::with_capacity(24);
    if hidden {
        for iy in 1..=4 {
            for ix in 1..=5 {
                points.push((r.left + w * ix / 6, r.top + ht * iy / 5));
            }
        }
    } else {
        for ix in 1..=3 {
            points.push((r.left + w * ix / 4, r.top - 4));
            points.push((r.left + w * ix / 4, r.bottom + 4));
        }
        for iy in 1..=2 {
            points.push((r.left - 4, r.top + ht * iy / 3));
            points.push((r.right + 4, r.top + ht * iy / 3));
        }
    }
    Some(points)
}

fn luma(colorref: u32) -> f32 {
    let (r, g, b) = (
        colorref & 0xFF,
        (colorref >> 8) & 0xFF,
        (colorref >> 16) & 0xFF,
    );
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0
}

// Mediana: un'icona chiara o un bordo scuro non ribaltano il tema.
fn median_and_spread(mut lumas: Vec<f32>) -> Option<(f32, f32)> {
    if lumas.is_empty() {
        return None;
    }
    lumas.sort_by(|a, b| a.total_cmp(b));
    Some((lumas[lumas.len() / 2], lumas[lumas.len() - 1] - lumas[0]))
}

// Non FindWindowW per titolo: con piu' istanze restituisce la prima che trova, magari di un'altra.
static HWND_CELL: AtomicIsize = AtomicIsize::new(0);
static UI_THREAD: AtomicU32 = AtomicU32::new(0);

fn hwnd() -> Option<HWND> {
    match HWND_CELL.load(Ordering::Relaxed) {
        0 => None,
        v => Some(HWND(v as _)),
    }
}

fn window_rect(h: HWND) -> Option<RECT> {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).ok()? };
    Some(r)
}

fn rect_of(h: HWND) -> Option<(i32, i32)> {
    let r = window_rect(h)?;
    Some((r.right - r.left, r.bottom - r.top))
}

// Niente filtro sulla visibilita': al primo frame la finestra non risulta ancora visibile.
fn thread_windows(thread_id: u32) -> Vec<HWND> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::EnumThreadWindows;
    use windows::core::BOOL;

    unsafe extern "system" fn collect(h: HWND, param: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(param.0 as *mut Vec<HWND>);
            list.push(h);
        }
        true.into()
    }

    let mut list: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumThreadWindows(
            thread_id,
            Some(collect),
            LPARAM(&mut list as *mut _ as isize),
        );
    }
    list.retain(|&h| rect_of(h).is_some_and(|(w, ht)| w > 0 && ht > 0));
    list
}

// A ogni frame dal thread della UI: None finche' la finestra non c'e', poi se e' esclusa dalla cattura.
pub fn keep_out_of_capture(hidden: Option<bool>, exclude: bool) -> Option<bool> {
    match hidden {
        None if adopt_window() => {
            hide_from_taskbar();
            Some(exclude && exclude_from_capture())
        }
        Some(true) => {
            exclude_from_capture();
            hidden
        }
        other => other,
    }
}

// Va chiamata dal thread della UI; nei primissimi frame puo' fallire: basta richiamarla.
fn adopt_window() -> bool {
    use windows::Win32::System::Threading::GetCurrentThreadId;

    let thread_id = unsafe { GetCurrentThreadId() };
    let windows = thread_windows(thread_id);
    // La principale e' la piu' grande: le altre sono popup.
    let Some(main) = windows
        .into_iter()
        .max_by_key(|&h| rect_of(h).map_or(0, |(w, ht)| w as i64 * ht as i64))
    else {
        return false;
    };
    UI_THREAD.store(thread_id, Ordering::Relaxed);
    HWND_CELL.store(main.0 as isize, Ordering::Relaxed);
    true
}

// Va richiamata di continuo: i menu e i tooltip che egui apre come finestre nascono senza affinity.
fn exclude_from_capture() -> bool {
    let thread_id = UI_THREAD.load(Ordering::Relaxed);
    if thread_id == 0 {
        return false;
    }
    let main = hwnd();
    let mut ok = false;
    for h in thread_windows(thread_id) {
        unsafe {
            let applied = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE).is_ok();
            if applied && Some(h) == main {
                ok = true;
            }
        }
    }
    ok
}

// A finestra nascosta: la taskbar legge gli stili quando la mostra, da visibile l'icona resterebbe.
fn hide_from_taskbar() {
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNA, ShowWindow};
    let Some(h) = hwnd() else { return };
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let wanted = tool_window(ex);
        if ex == wanted {
            return;
        }
        let _ = ShowWindow(h, SW_HIDE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, wanted);
        let _ = ShowWindow(h, SW_SHOWNA);
    }
}

// Fuori dalla taskbar e da Alt+Tab.
fn tool_window(ex: isize) -> isize {
    (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize)
}

fn ensure_layered(h: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, WS_THICKFRAME};
    unsafe {
        // Sul bordo di sizing il cursore lo decide Windows, non egui: via il bordo, si ridimensiona dalla maniglia.
        let style = GetWindowLongPtrW(h, GWL_STYLE);
        if style & WS_THICKFRAME.0 as isize != 0 {
            SetWindowLongPtrW(h, GWL_STYLE, style & !(WS_THICKFRAME.0 as isize));
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        // winit riscrive gli stili estesi: senza rimetterli la finestra torna opaca e ricompare in Alt+Tab.
        let wanted = tool_window(ex) | WS_EX_LAYERED.0 as isize;
        if ex != wanted {
            SetWindowLongPtrW(h, GWL_EXSTYLE, wanted);
        }
    }
}

fn to_dib(pixels: &[u8], dst: &mut [u8], w: i32, h: i32) {
    for y in 0..h {
        let src_row = (h - 1 - y) * w * 4; // OpenGL legge dal basso
        let dst_row = y * w * 4;
        for x in 0..w {
            let si = (src_row + x * 4) as usize;
            let di = (dst_row + x * 4) as usize;
            // Gia' premoltiplicato da egui: solo RGBA in BGRA, rimoltiplicare scurisce i fondi chiari.
            dst[di] = pixels[si + 2];
            dst[di + 1] = pixels[si + 1];
            dst[di + 2] = pixels[si];
            dst[di + 3] = pixels[si + 3];
        }
    }
}

// Unico modo per fondo semitrasparente e testo pieno; Windows usa lo stesso alpha per far passare i clic.
fn present(pixels: &[u8], w: i32, h: i32) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GetDC, HGDIOBJ, ReleaseDC, SelectObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

    let Some(hwnd) = hwnd() else { return };
    ensure_layered(hwnd);
    if w <= 0 || h <= 0 || pixels.len() < (w * h * 4) as usize {
        return;
    }

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return;
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // negativo: bitmap dall'alto verso il basso
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(screen_dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let Ok(dib) = dib else {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return;
        };
        let old = SelectObject(mem_dc, HGDIOBJ(dib.0));

        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        to_dib(pixels, dst, w, h);

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let size = SIZE { cx: w, cy: h };
        let src = POINT { x: 0, y: 0 };
        let _ = UpdateLayeredWindow(
            hwnd,
            Some(screen_dc),
            None,
            Some(&size),
            Some(mem_dc),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );

        SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ(dib.0));
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
    }
}

// Sul layer Debug il callback e' l'ultimo disegnato, quindi legge il framebuffer completo.
pub fn present_frame(ctx: &egui::Context) {
    let rect = ctx.viewport_rect();
    let size = rect.size() * ctx.pixels_per_point();
    let (w, h) = (size.x.round() as i32, size.y.round() as i32);
    if w <= 0 || h <= 0 {
        return;
    }

    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Debug,
        egui::Id::new("present"),
    ));
    painter.add(egui::PaintCallback {
        rect,
        callback: std::sync::Arc::new(eframe::egui_glow::CallbackFn::new(move |_info, painter| {
            use eframe::glow::HasContext as _;
            // ~2 MB nuovi a ogni frame: se il ridisegno diventa continuo, riusare il buffer.
            let mut buf = vec![0u8; (w * h * 4) as usize];
            unsafe {
                painter.gl().read_pixels(
                    0,
                    0,
                    w,
                    h,
                    eframe::glow::RGBA,
                    eframe::glow::UNSIGNED_BYTE,
                    eframe::glow::PixelPackData::Slice(Some(&mut buf)),
                );
            }
            present(&buf, w, h);
        })),
    });
}

pub fn audio_devices(capture: bool) -> Vec<String> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        DEVICE_STATE_ACTIVE, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eRender,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};

    let list = || -> windows::core::Result<Vec<String>> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let flow = if capture { eCapture } else { eRender };
            let found = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            let mut names = Vec::new();
            for i in 0..found.GetCount()? {
                let store = found.Item(i)?.OpenPropertyStore(STGM_READ)?;
                let mut name = store.GetValue(&PKEY_Device_FriendlyName)?;
                if let Ok(text) = name.Anonymous.Anonymous.Anonymous.pwszVal.to_string() {
                    names.push(text);
                }
                let _ = PropVariantClear(&mut name);
            }
            Ok(names)
        }
    };
    list().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_go_from_bottom_up_rgba_to_top_down_bgra() {
        let gl = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let mut dib = [0u8; 16];
        to_dib(&gl, &mut dib, 2, 2);
        assert_eq!(dib, [11, 10, 9, 12, 15, 14, 13, 16, 3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn the_window_stays_a_layered_tool_window() {
        let (app, tool, layered) = (
            WS_EX_APPWINDOW.0 as isize,
            WS_EX_TOOLWINDOW.0 as isize,
            WS_EX_LAYERED.0 as isize,
        );
        assert_eq!(tool_window(app | 0x8), tool | 0x8);
        assert_eq!(tool_window(tool), tool);
        for ex in [0, app, tool, layered, app | layered | 0x100] {
            assert_eq!(tool_window(ex) | layered, (ex | layered | tool) & !app);
        }
    }

    #[test]
    fn backdrop_is_sampled_inside_when_hidden_and_around_when_visible() {
        let r = RECT {
            left: 100,
            top: 200,
            right: 700,
            bottom: 700,
        };
        let inside = sample_points(r, true).unwrap();
        assert_eq!(inside.len(), 20);
        assert_eq!(inside[0], (200, 300));
        assert!(
            inside
                .iter()
                .all(|&(x, y)| x > 100 && x < 700 && y > 200 && y < 700)
        );
        let around = sample_points(r, false).unwrap();
        assert_eq!(around.len(), 10);
        assert!(
            around
                .iter()
                .all(|&(x, y)| !(100..=700).contains(&x) || !(200..=700).contains(&y))
        );
        assert_eq!(
            sample_points(
                RECT {
                    left: 5,
                    top: 5,
                    right: 5,
                    bottom: 50
                },
                true
            ),
            None
        );
    }

    #[test]
    fn backdrop_is_the_median_luma_and_its_spread() {
        assert!((luma(0x00FF_FFFF) - 1.0).abs() < 1e-6);
        assert_eq!(luma(0), 0.0);
        assert!((luma(0x0000_00FF) - 0.299).abs() < 1e-6);
        assert_eq!(median_and_spread(vec![0.75, 0.25, 0.5]), Some((0.5, 0.5)));
        assert_eq!(median_and_spread(Vec::new()), None);
    }
}
