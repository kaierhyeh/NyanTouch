#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cat;
mod math;
mod panel;
mod render;

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;
use windows::core::w;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, COLORREF, ERROR_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, SIZE, WPARAM,
};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW,
    MonitorFromPoint, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyWindow, DispatchMessageW, GetCursorInfo, GetCursorPos, LoadCursorW, LoadIconW,
    MsgWaitForMultipleObjectsEx, PeekMessageW, PostQuitMessage, RegisterClassExW,
    SetForegroundWindow, SetWindowPos, SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx,
    UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, CURSORINFO, HC_ACTION, HHOOK, HICON, HWND_TOPMOST,
    ICONINFO, IDC_APPSTARTING, IDC_ARROW, IDC_WAIT, IDI_APPLICATION, KBDLLHOOKSTRUCT, MSG,
    MSLLHOOKSTRUCT, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, SWP_NOACTIVATE, SWP_NOSIZE,
    SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, ULW_ALPHA, WA_INACTIVE, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WM_ACTIVATE, WM_CAPTURECHANGED, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WM_USER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use crate::cat::{CatController, Coat, PawSide, SCALE_LARGE};
use crate::math::Vec2;
use crate::panel::{
    hit_test, render_panel, slider_scale_from_x, Lang, PanelState, PanelTarget, PANEL_H, PANEL_W,
};
use crate::render::{render_cat, render_cursor_dot, render_tray_icon, rgba_to_bgra};

const CANVAS_SIZE: u32 = 320;
const DOT_SIZE: u32 = 24;
const WM_TRAY: u32 = WM_USER + 1;

const VK_ESCAPE: u32 = 0x1B;
const VK_VOLUME_MUTE: u32 = 0xAD;
const VK_VOLUME_DOWN: u32 = 0xAE;
const VK_VOLUME_UP: u32 = 0xAF;

fn detect_default_lang() -> Lang {
    // Traditional Chinese LCIDs: zh-TW (0x0404), zh-HK (0x0C04), zh-MO (0x1404), zh-Hant (0x7C04)
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    if matches!(lang_id, 0x0404 | 0x0C04 | 0x1404 | 0x7C04) {
        Lang::ZhTw
    } else {
        Lang::En
    }
}

fn tray_tip_for(lang: Lang) -> &'static str {
    match lang {
        Lang::ZhTw => "Neko (左鍵設定面板 / 右鍵暫停與繼續)",
        Lang::En => "Neko (Left-click: Settings / Right-click: Pause)",
    }
}

fn set_tray_tip(nid: &mut NOTIFYICONDATAW, tip: &str) {
    nid.szTip.fill(0);
    for (i, ch) in tip.encode_utf16().enumerate() {
        if i + 1 < nid.szTip.len() {
            nid.szTip[i] = ch;
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum InputEvent {
    Move(i32, i32),
    LeftDown,
    LeftUp,
    Click(PawSide),
    Wheel(i32),
    VolumeKey(bool),
    TogglePause,
    TogglePanel,
    PanelClose,
    PanelHover(f32, f32),
    PanelDown(f32, f32),
    PanelUp,
    Quit,
}

static EVENTS: OnceLock<Mutex<Vec<InputEvent>>> = OnceLock::new();

const MAX_QUEUED_EVENTS: usize = 2048;

fn push_event(ev: InputEvent) {
    if let Some(m) = EVENTS.get() {
        if let Ok(mut q) = m.lock() {
            // Bound queue length while always preserving control/panel commands.
            if q.len() < MAX_QUEUED_EVENTS || !matches!(ev, InputEvent::Move(_, _)) {
                q.push(ev);
            }
        }
    }
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && lparam.0 != 0 {
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        match wparam.0 as u32 {
            WM_MOUSEMOVE => {
                push_event(InputEvent::Move(info.pt.x, info.pt.y));
            }
            WM_LBUTTONDOWN => {
                push_event(InputEvent::LeftDown);
            }
            WM_LBUTTONUP => {
                push_event(InputEvent::LeftUp);
            }
            WM_RBUTTONDOWN => {
                push_event(InputEvent::Click(PawSide::Right));
            }
            WM_MBUTTONDOWN => {
                push_event(InputEvent::Click(PawSide::Both));
            }
            WM_MOUSEWHEEL => {
                let delta = ((info.mouseData >> 16) as i16) as i32;
                push_event(InputEvent::Wheel(delta));
            }
            _ => {}
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

unsafe extern "system" fn keyboard_hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code == HC_ACTION as i32 && lparam.0 != 0 {
        let msg = wparam.0 as u32;
        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            match info.vkCode {
                VK_VOLUME_UP | VK_VOLUME_DOWN => {
                    push_event(InputEvent::VolumeKey(true));
                }
                VK_VOLUME_MUTE => {
                    push_event(InputEvent::VolumeKey(false));
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY => {
            let ev = lparam.0 as u32;
            if ev == WM_LBUTTONUP {
                push_event(InputEvent::TogglePanel);
            } else if ev == WM_RBUTTONUP {
                // One-click right-click toggles Pause / Resume immediately!
                push_event(InputEvent::TogglePause);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            push_event(InputEvent::Quit);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn lparam_xy(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    (x, y)
}

unsafe extern "system" fn panel_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == WA_INACTIVE as usize {
                push_event(InputEvent::PanelClose);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u32 == VK_ESCAPE {
                push_event(InputEvent::PanelClose);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            push_event(InputEvent::PanelHover(x, y));
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let _ = SetCapture(hwnd);
            push_event(InputEvent::PanelDown(x, y));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            push_event(InputEvent::PanelUp);
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            push_event(InputEvent::PanelUp);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

struct HighResTimer {
    active: bool,
}

impl HighResTimer {
    fn new() -> Self {
        Self { active: false }
    }

    fn set_active(&mut self, want: bool) {
        if want && !self.active {
            unsafe {
                timeBeginPeriod(1);
            }
            self.active = true;
        } else if !want && self.active {
            unsafe {
                timeEndPeriod(1);
            }
            self.active = false;
        }
    }
}

impl Drop for HighResTimer {
    fn drop(&mut self) {
        self.set_active(false);
    }
}

struct LayeredSurface {
    mem_dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl LayeredSurface {
    unsafe fn new(width: u32, height: u32) -> Self {
        let mem_dc = CreateCompatibleDC(HDC::default());
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
            .expect("Failed to create DIBSection");
        assert!(!bits_ptr.is_null(), "CreateDIBSection returned null pixel buffer");
        SelectObject(mem_dc, bitmap);

        Self {
            mem_dc,
            bitmap,
            bits: bits_ptr as *mut u8,
            width,
            height,
        }
    }

    unsafe fn present(&mut self, hwnd: HWND, pixmap: &Pixmap, dst_x: i32, dst_y: i32) {
        let byte_len = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|n| n.checked_mul(4))
            .expect("Surface dimensions overflow");
        assert_eq!(pixmap.data().len(), byte_len, "Pixmap size mismatch");
        let dst = std::slice::from_raw_parts_mut(self.bits, byte_len);
        rgba_to_bgra(pixmap.data(), dst);

        let dst_pt = POINT { x: dst_x, y: dst_y };
        let src_pt = POINT { x: 0, y: 0 };
        let win_size = SIZE {
            cx: self.width as i32,
            cy: self.height as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        let _ = UpdateLayeredWindow(
            hwnd,
            HDC::default(),
            Some(&dst_pt),
            Some(&win_size),
            self.mem_dc,
            Some(&src_pt),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
    }
}

impl Drop for LayeredSurface {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

unsafe fn create_cat_tray_icon() -> Option<HICON> {
    let size = 32u32;
    let pm = render_tray_icon(size);
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    rgba_to_bgra(pm.data(), &mut bgra);

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let dc = CreateCompatibleDC(HDC::default());
    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let hbm_color = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0).ok()?;
    if bits_ptr.is_null() {
        let _ = DeleteObject(hbm_color);
        let _ = DeleteDC(dc);
        return None;
    }
    std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits_ptr as *mut u8, bgra.len());
    let hbm_mask = CreateBitmap(size as i32, size as i32, 1, 1, None);

    let ii = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let icon = CreateIconIndirect(&ii).ok();

    let _ = DeleteObject(hbm_color);
    let _ = DeleteObject(hbm_mask);
    let _ = DeleteDC(dc);
    icon
}

unsafe fn compute_panel_pos(anchor: POINT) -> (i32, i32) {
    let mon = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(mon, &mut mi).as_bool() {
        let w = mi.rcWork;
        let px = (anchor.x - (PANEL_W as i32) / 2).clamp(w.left + 6, w.right - PANEL_W as i32 - 6);
        let py = if anchor.y > (w.top + w.bottom) / 2 {
            // Taskbar at bottom -> open neatly above tray icon
            (w.bottom - PANEL_H as i32 - 6).max(w.top + 6)
        } else {
            // Taskbar at top -> open neatly below tray icon
            (w.top + 6).min(w.bottom - PANEL_H as i32 - 6)
        };
        (px, py)
    } else {
        (anchor.x - PANEL_W as i32, anchor.y - PANEL_H as i32)
    }
}

fn main() {
    let current_lang = detect_default_lang();
    let _ = EVENTS.set(Mutex::new(Vec::with_capacity(64)));

    unsafe {
        // Single-instance guard so double-clicking .exe twice never overlaps two cats
        let single_mutex = CreateMutexW(None, false, w!("Local\\RustCatCursorSingleInstance_v1"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = single_mutex {
                let _ = CloseHandle(h);
            }
            return;
        }

        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let overlay_class = w!("RustCatCursorOverlayClass");
        let panel_class = w!("NekoSettingsPanelClass");

        let wc_overlay = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hinst,
            lpszClassName: overlay_class,
            ..Default::default()
        };
        RegisterClassExW(&wc_overlay);

        let wc_panel = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(panel_wnd_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: panel_class,
            ..Default::default()
        };
        RegisterClassExW(&wc_panel);

        let overlay_ex = WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;

        // 1. Main Cat Overlay Window
        let hwnd = CreateWindowExW(
            overlay_ex,
            overlay_class,
            w!("Neko"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            CANVAS_SIZE as i32,
            CANVAS_SIZE as i32,
            None,
            None,
            hinst,
            None,
        )
        .expect("Failed to create overlay window");

        // 2. Precision Cat-Styled Sticker Cursor Dot Window
        let dot_hwnd = CreateWindowExW(
            overlay_ex,
            overlay_class,
            w!("Neko Dot"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            DOT_SIZE as i32,
            DOT_SIZE as i32,
            None,
            None,
            hinst,
            None,
        )
        .expect("Failed to create dot window");

        // 3. Modern Rounded Popover Settings Panel Window (initially hidden)
        let panel_ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let panel_hwnd = CreateWindowExW(
            panel_ex,
            panel_class,
            w!("Neko Settings"),
            WS_POPUP,
            0,
            0,
            PANEL_W as i32,
            PANEL_H as i32,
            None,
            None,
            hinst,
            None,
        )
        .expect("Failed to create settings panel window");

        let mut init_pt = POINT::default();
        let _ = GetCursorPos(&mut init_pt);

        let mut dot_surface = LayeredSurface::new(DOT_SIZE, DOT_SIZE);
        let mut dot_pixmap = render_cursor_dot(DOT_SIZE, Coat::Black);
        dot_surface.present(
            dot_hwnd,
            &dot_pixmap,
            init_pt.x - (DOT_SIZE as i32) / 2,
            init_pt.y - (DOT_SIZE as i32) / 2,
        );

        let mut panel_surface = LayeredSurface::new(PANEL_W, PANEL_H);
        let mut panel_pixmap = Pixmap::new(PANEL_W, PANEL_H).expect("Failed to allocate panel pixmap");
        let mut panel_open = false;
        let mut panel_pos = (0i32, 0i32);
        let mut last_panel_close = Instant::now() - Duration::from_secs(10);

        // Register system tray icon with custom procedural cat-head icon
        let custom_icon = create_cat_tray_icon();
        let tray_hicon = custom_icon
            .unwrap_or_else(|| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: tray_hicon,
            ..Default::default()
        };
        set_tray_tip(&mut nid, tray_tip_for(current_lang));
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        // Global Mouse + Volume-Key Hooks (unhooked completely whenever paused -> 0ms OS mouse lag!)
        let mut mouse_hook: Option<HHOOK> =
            SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), hinst, 0).ok();
        let mut kbd_hook: Option<HHOOK> =
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), hinst, 0).ok();

        // Standard Windows Wait/Busy cursor handles for automatic Loading animation detection
        let h_wait = LoadCursorW(None, IDC_WAIT).ok();
        let h_appstarting = LoadCursorW(None, IDC_APPSTARTING).ok();
        let mut last_cursor_poll = Instant::now();
        let mut manual_loading = false;

        let mut controller = CatController::new(Vec2::new(init_pt.x as f32, init_pt.y as f32));
        let mut panel_state = PanelState {
            lang: current_lang,
            coat: controller.coat,
            scale: controller.scale,
            paused: controller.paused,
            show_dot: controller.show_dot,
            manual_load: manual_loading,
            show_bones: controller.show_bones,
            hover: PanelTarget::None,
            dragging_slider: false,
        };
        let mut panel_dirty = false;

        let mut surface = LayeredSurface::new(CANVAS_SIZE, CANVAS_SIZE);
        let mut pixmap = Pixmap::new(CANVAS_SIZE, CANVAS_SIZE).expect("Failed to allocate pixmap");

        let mut last_dot_pos = (init_pt.x, init_pt.y);
        let mut last_tick = Instant::now();
        let mut hi_timer = HighResTimer::new();
        let mut running = true;

        let cursor_in_panel = |pt: (i32, i32), open: bool, ppos: (i32, i32)| -> bool {
            open && pt.0 >= ppos.0
                && pt.0 <= ppos.0 + PANEL_W as i32
                && pt.1 >= ppos.1
                && pt.1 <= ppos.1 + PANEL_H as i32
        };

        while running {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    running = false;
                }
                DispatchMessageW(&msg);
            }

            let mut drained = Vec::new();
            if let Some(m) = EVENTS.get() {
                if let Ok(mut q) = m.lock() {
                    std::mem::swap(&mut *q, &mut drained);
                }
            }

            let mut latest_move: Option<(i32, i32)> = None;
            let mut coat_changed = false;

            for ev in drained {
                match ev {
                    InputEvent::Move(x, y) => {
                        if !controller.paused {
                            latest_move = Some((x, y));
                            // Avoid making the cat chase/swat while dragging the settings slider
                            if !panel_state.dragging_slider {
                                controller.on_mouse_move(Vec2::new(x as f32, y as f32));
                            }
                        }
                    }
                    InputEvent::LeftDown => {
                        let cur = latest_move.unwrap_or(last_dot_pos);
                        if !controller.paused
                            && !panel_state.dragging_slider
                            && !cursor_in_panel(cur, panel_open, panel_pos)
                        {
                            controller.on_left_down();
                        }
                    }
                    InputEvent::LeftUp => {
                        controller.on_left_up();
                    }
                    InputEvent::Click(side) => {
                        let cur = latest_move.unwrap_or(last_dot_pos);
                        if !controller.paused && !cursor_in_panel(cur, panel_open, panel_pos) {
                            controller.on_click(side);
                        }
                    }
                    InputEvent::Wheel(delta) => {
                        let cur = latest_move.unwrap_or(last_dot_pos);
                        if !controller.paused && !cursor_in_panel(cur, panel_open, panel_pos) {
                            controller.on_wheel(delta);
                        }
                    }
                    InputEvent::VolumeKey(loud) => {
                        if !controller.paused {
                            controller.on_volume_key(loud);
                        }
                    }
                    InputEvent::TogglePause => {
                        controller.paused = !controller.paused;
                        panel_state.paused = controller.paused;
                        panel_dirty = true;
                        if controller.paused {
                            if let Some(mh) = mouse_hook.take() {
                                let _ = UnhookWindowsHookEx(mh);
                            }
                            if let Some(kh) = kbd_hook.take() {
                                let _ = UnhookWindowsHookEx(kh);
                            }
                            let _ = ShowWindow(hwnd, SW_HIDE);
                            let _ = ShowWindow(dot_hwnd, SW_HIDE);
                        } else {
                            if mouse_hook.is_none() {
                                mouse_hook = SetWindowsHookExW(
                                    WH_MOUSE_LL,
                                    Some(mouse_hook_proc),
                                    hinst,
                                    0,
                                )
                                .ok();
                            }
                            if kbd_hook.is_none() {
                                kbd_hook = SetWindowsHookExW(
                                    WH_KEYBOARD_LL,
                                    Some(keyboard_hook_proc),
                                    hinst,
                                    0,
                                )
                                .ok();
                            }
                            let mut cur_pt = POINT::default();
                            if GetCursorPos(&mut cur_pt).is_ok() {
                                controller.on_mouse_move(Vec2::new(
                                    cur_pt.x as f32,
                                    cur_pt.y as f32,
                                ));
                                latest_move = Some((cur_pt.x, cur_pt.y));
                            }
                            last_tick = Instant::now();
                            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                            let _ = ShowWindow(
                                dot_hwnd,
                                if controller.show_dot {
                                    SW_SHOWNOACTIVATE
                                } else {
                                    SW_HIDE
                                },
                            );
                        }
                    }
                    InputEvent::TogglePanel => {
                        if panel_open {
                            panel_open = false;
                            panel_state.dragging_slider = false;
                            panel_state.hover = PanelTarget::None;
                            last_panel_close = Instant::now();
                            let _ = ShowWindow(panel_hwnd, SW_HIDE);
                        } else if last_panel_close.elapsed() > Duration::from_millis(200) {
                            let mut pt = POINT::default();
                            let _ = GetCursorPos(&mut pt);
                            panel_pos = compute_panel_pos(pt);
                            panel_state.hover = PanelTarget::None;
                            panel_state.dragging_slider = false;
                            panel_open = true;
                            render_panel(&mut panel_pixmap, &panel_state);
                            panel_surface.present(panel_hwnd, &panel_pixmap, panel_pos.0, panel_pos.1);
                            let _ = ShowWindow(panel_hwnd, SW_SHOW);
                            let _ = SetForegroundWindow(panel_hwnd);
                            panel_dirty = false;
                        }
                    }
                    InputEvent::PanelClose => {
                        if panel_open {
                            panel_open = false;
                            panel_state.dragging_slider = false;
                            panel_state.hover = PanelTarget::None;
                            last_panel_close = Instant::now();
                            let _ = ShowWindow(panel_hwnd, SW_HIDE);
                        }
                    }
                    InputEvent::PanelHover(x, y) => {
                        if panel_open {
                            if panel_state.dragging_slider {
                                let new_scale = slider_scale_from_x(x);
                                if (new_scale - controller.scale).abs() > 0.002 {
                                    controller.scale = new_scale;
                                    panel_state.scale = new_scale;
                                    panel_dirty = true;
                                }
                            } else {
                                let h = hit_test(x, y);
                                if h != panel_state.hover {
                                    panel_state.hover = h;
                                    panel_dirty = true;
                                }
                            }
                        }
                    }
                    InputEvent::PanelDown(x, y) => {
                        if panel_open {
                            let target = hit_test(x, y);
                            panel_state.hover = target;
                            match target {
                                PanelTarget::LangBtn => {
                                    panel_state.lang = match panel_state.lang {
                                        Lang::En => Lang::ZhTw,
                                        Lang::ZhTw => Lang::En,
                                    };
                                    set_tray_tip(&mut nid, tray_tip_for(panel_state.lang));
                                    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                                    panel_dirty = true;
                                }
                                PanelTarget::Coat(c) => {
                                    controller.coat = c;
                                    panel_state.coat = c;
                                    coat_changed = true;
                                    panel_dirty = true;
                                }
                                PanelTarget::SizeReset => {
                                    controller.scale = SCALE_LARGE;
                                    panel_state.scale = SCALE_LARGE;
                                    panel_dirty = true;
                                }
                                PanelTarget::SizeSlider => {
                                    panel_state.dragging_slider = true;
                                    let new_scale = slider_scale_from_x(x);
                                    controller.scale = new_scale;
                                    panel_state.scale = new_scale;
                                    panel_dirty = true;
                                }
                                PanelTarget::ToggleDot => {
                                    controller.show_dot = !controller.show_dot;
                                    panel_state.show_dot = controller.show_dot;
                                    let _ = ShowWindow(
                                        dot_hwnd,
                                        if controller.show_dot && !controller.paused {
                                            SW_SHOWNOACTIVATE
                                        } else {
                                            SW_HIDE
                                        },
                                    );
                                    panel_dirty = true;
                                }
                                PanelTarget::ToggleLoad => {
                                    manual_loading = !manual_loading;
                                    panel_state.manual_load = manual_loading;
                                    controller.set_system_loading(manual_loading);
                                    panel_dirty = true;
                                }
                                PanelTarget::ToggleBones => {
                                    controller.show_bones = !controller.show_bones;
                                    panel_state.show_bones = controller.show_bones;
                                    panel_dirty = true;
                                }
                                PanelTarget::PauseBtn => {
                                    push_event(InputEvent::TogglePause);
                                }
                                PanelTarget::ExitBtn => {
                                    running = false;
                                }
                                PanelTarget::None => {}
                            }
                        }
                    }
                    InputEvent::PanelUp => {
                        if panel_state.dragging_slider {
                            panel_state.dragging_slider = false;
                            panel_dirty = true;
                        }
                    }
                    InputEvent::Quit => {
                        running = false;
                    }
                }
            }

            if !running {
                break;
            }

            if panel_open && panel_dirty {
                render_panel(&mut panel_pixmap, &panel_state);
                panel_surface.present(panel_hwnd, &panel_pixmap, panel_pos.0, panel_pos.1);
                panel_dirty = false;
            }

            if coat_changed {
                dot_pixmap = render_cursor_dot(DOT_SIZE, controller.coat);
                dot_surface.present(
                    dot_hwnd,
                    &dot_pixmap,
                    last_dot_pos.0 - (DOT_SIZE as i32) / 2,
                    last_dot_pos.1 - (DOT_SIZE as i32) / 2,
                );
            }

            if let Some((x, y)) = latest_move {
                if !controller.paused && controller.show_dot && (x, y) != last_dot_pos {
                    last_dot_pos = (x, y);
                    let _ = SetWindowPos(
                        dot_hwnd,
                        HWND_TOPMOST,
                        x - (DOT_SIZE as i32) / 2,
                        y - (DOT_SIZE as i32) / 2,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }

            // Poll Windows system busy/loading cursor every ~140ms
            if !controller.paused && last_cursor_poll.elapsed() >= Duration::from_millis(140) {
                last_cursor_poll = Instant::now();
                let mut ci = CURSORINFO {
                    cbSize: std::mem::size_of::<CURSORINFO>() as u32,
                    ..Default::default()
                };
                let sys_busy = if GetCursorInfo(&mut ci).is_ok() {
                    let cur = ci.hCursor;
                    h_wait.map_or(false, |h| h == cur)
                        || h_appstarting.map_or(false, |h| h == cur)
                } else {
                    false
                };
                controller.set_system_loading(manual_loading || sys_busy);
            }

            let now = Instant::now();
            let dt = (now - last_tick).as_secs_f32();
            last_tick = now;

            if !controller.paused {
                controller.update(dt);
                let pose = controller.evaluate_pose();
                render_cat(&mut pixmap, &pose, controller.coat, controller.scale, controller.show_bones);
                surface.present(
                    hwnd,
                    &pixmap,
                    controller.pos.x.round() as i32 - (CANVAS_SIZE as i32) / 2,
                    controller.pos.y.round() as i32 - (CANVAS_SIZE as i32 * 64) / 100,
                );
            }

            // Dynamic 1ms Windows timer: active ONLY while the cat is awake & animating at 60 FPS!
            hi_timer.set_active(!controller.paused && !controller.is_sleeping());

            if controller.paused {
                let _ = MsgWaitForMultipleObjectsEx(
                    None,
                    INFINITE,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
            } else {
                let frame_budget = if controller.is_sleeping() && !panel_open {
                    Duration::from_millis(50)
                } else {
                    Duration::from_millis(16)
                };
                loop {
                    let elapsed = now.elapsed();
                    if elapsed >= frame_budget {
                        break;
                    }
                    let remain_ms = (frame_budget - elapsed).as_millis().max(1) as u32;
                    let _ = MsgWaitForMultipleObjectsEx(
                        None,
                        remain_ms,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                    let mut wmsg = MSG::default();
                    while PeekMessageW(&mut wmsg, None, 0, 0, PM_REMOVE).as_bool() {
                        if wmsg.message == WM_QUIT {
                            running = false;
                        }
                        DispatchMessageW(&wmsg);
                    }
                    if !running {
                        break;
                    }
                    if controller.is_sleeping() || panel_open {
                        let has_events = EVENTS
                            .get()
                            .and_then(|m| m.lock().ok())
                            .map(|q| !q.is_empty())
                            .unwrap_or(false);
                        if has_events {
                            break;
                        }
                    }
                }
            }
        }

        if let Some(mh) = mouse_hook {
            let _ = UnhookWindowsHookEx(mh);
        }
        if let Some(kh) = kbd_hook {
            let _ = UnhookWindowsHookEx(kh);
        }
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        if let Some(icon) = custom_icon {
            let _ = DestroyIcon(icon);
        }
        let _ = DestroyWindow(panel_hwnd);
        let _ = DestroyWindow(dot_hwnd);
        let _ = DestroyWindow(hwnd);
        if let Ok(h) = single_mutex {
            let _ = CloseHandle(h);
        }
    }
}
