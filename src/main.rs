#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cat;
mod math;
mod render;

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, COLORREF, ERROR_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreateIconIndirect, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorInfo,
    GetCursorPos, LoadCursorW, LoadIconW, MsgWaitForMultipleObjectsEx, PeekMessageW,
    PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetWindowPos, SetWindowsHookExW,
    ShowWindow, TrackPopupMenu, UnhookWindowsHookEx, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW,
    CURSORINFO, HC_ACTION, HHOOK, HICON, HWND_TOPMOST, ICONINFO, IDC_APPSTARTING, IDC_WAIT,
    IDI_APPLICATION, KBDLLHOOKSTRUCT, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG,
    MSLLHOOKSTRUCT, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, SWP_NOACTIVATE, SWP_NOSIZE,
    SW_HIDE, SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, ULW_ALPHA,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_COMMAND, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WM_USER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use crate::cat::{CatController, Coat, PawSide, SCALE_LARGE, SCALE_MEDIUM, SCALE_SMALL, SCALE_XL};
use crate::math::Vec2;
use crate::render::{render_cat, render_cursor_dot, render_tray_icon, rgba_to_bgra};

const CANVAS_SIZE: u32 = 320;
const DOT_SIZE: u32 = 24;
const WM_TRAY: u32 = WM_USER + 1;

const VK_VOLUME_MUTE: u32 = 0xAD;
const VK_VOLUME_DOWN: u32 = 0xAE;
const VK_VOLUME_UP: u32 = 0xAF;

const IDM_PAUSE: usize = 1001;
const IDM_TOGGLE_DOT: usize = 1002;
const IDM_PREVIEW_LOAD: usize = 1003;
const IDM_TOGGLE_BONES: usize = 1004;
const IDM_COAT_BLACK: usize = 1010;
const IDM_COAT_ORANGE: usize = 1011;
const IDM_COAT_WHITE: usize = 1012;
const IDM_COAT_CALICO: usize = 1013;
const IDM_SIZE_SMALL: usize = 1020;
const IDM_SIZE_MEDIUM: usize = 1021;
const IDM_SIZE_LARGE: usize = 1022;
const IDM_SIZE_XL: usize = 1023;
const IDM_EXIT: usize = 1099;

#[derive(Clone, Copy, Debug)]
enum InputEvent {
    Move(i32, i32),
    LeftDown,
    LeftUp,
    Click(PawSide),
    Wheel(i32),
    VolumeKey(bool),
    MenuCmd(usize),
    Quit,
}

static EVENTS: OnceLock<Mutex<Vec<InputEvent>>> = OnceLock::new();
static CURRENT_COAT: OnceLock<Mutex<Coat>> = OnceLock::new();
static CURRENT_SCALE: OnceLock<Mutex<f32>> = OnceLock::new();
static CURRENT_PAUSED: OnceLock<Mutex<bool>> = OnceLock::new();
static CURRENT_SHOW_DOT: OnceLock<Mutex<bool>> = OnceLock::new();
static CURRENT_MANUAL_LOAD: OnceLock<Mutex<bool>> = OnceLock::new();
static CURRENT_SHOW_BONES: OnceLock<Mutex<bool>> = OnceLock::new();

const MAX_QUEUED_EVENTS: usize = 2048;

fn push_event(ev: InputEvent) {
    if let Some(m) = EVENTS.get() {
        if let Ok(mut q) = m.lock() {
            // Bound queue length so leaving a modal menu open can never grow memory unbounded;
            // always preserve control commands (MenuCmd / Quit).
            if q.len() < MAX_QUEUED_EVENTS
                || matches!(ev, InputEvent::MenuCmd(_) | InputEvent::Quit)
            {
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

unsafe fn show_tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };

    let paused = CURRENT_PAUSED
        .get()
        .and_then(|m| m.lock().ok())
        .map(|g| *g)
        .unwrap_or(false);
    let show_dot = CURRENT_SHOW_DOT
        .get()
        .and_then(|m| m.lock().ok())
        .map(|g| *g)
        .unwrap_or(true);
    let manual_load = CURRENT_MANUAL_LOAD
        .get()
        .and_then(|m| m.lock().ok())
        .map(|g| *g)
        .unwrap_or(false);
    let show_bones = CURRENT_SHOW_BONES
        .get()
        .and_then(|m| m.lock().ok())
        .map(|g| *g)
        .unwrap_or(false);
    let coat = CURRENT_COAT
        .get()
        .and_then(|m| m.lock().ok())
        .map(|g| *g)
        .unwrap_or(Coat::Black);
    let scale = CURRENT_SCALE
        .get()
        .and_then(|m| m.lock().ok())
        .map(|g| *g)
        .unwrap_or(SCALE_LARGE);

    let chk = |cond: bool| if cond { MF_STRING | MF_CHECKED } else { MF_STRING | MF_UNCHECKED };

    let _ = AppendMenuW(menu, chk(paused), IDM_PAUSE, w!("暫停貓咪 (Pause)"));
    let _ = AppendMenuW(menu, chk(show_dot), IDM_TOGGLE_DOT, w!("顯示游標貼紙定位點"));
    let _ = AppendMenuW(menu, chk(manual_load), IDM_PREVIEW_LOAD, w!("常駐載入動畫 (Load)"));
    let _ = AppendMenuW(menu, chk(show_bones), IDM_TOGGLE_BONES, w!("顯示骨架 (Show bones)"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, chk(coat == Coat::Black), IDM_COAT_BLACK, w!("毛色：黑貓"));
    let _ = AppendMenuW(menu, chk(coat == Coat::Orange), IDM_COAT_ORANGE, w!("毛色：橘貓"));
    let _ = AppendMenuW(menu, chk(coat == Coat::White), IDM_COAT_WHITE, w!("毛色：白貓"));
    let _ = AppendMenuW(menu, chk(coat == Coat::Calico), IDM_COAT_CALICO, w!("毛色：三花"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, chk(scale < 0.85), IDM_SIZE_SMALL, w!("大小：小"));
    let _ = AppendMenuW(
        menu,
        chk((0.85..=1.12).contains(&scale)),
        IDM_SIZE_MEDIUM,
        w!("大小：中"),
    );
    let _ = AppendMenuW(
        menu,
        chk((1.12..=1.45).contains(&scale)),
        IDM_SIZE_LARGE,
        w!("大小：大（預設）"),
    );
    let _ = AppendMenuW(menu, chk(scale > 1.45), IDM_SIZE_XL, w!("大小：特大"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, IDM_EXIT, w!("結束 (Exit)"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY => {
            let ev = lparam.0 as u32;
            if ev == WM_LBUTTONUP {
                show_tray_menu(hwnd);
            } else if ev == WM_RBUTTONUP {
                // One-click right-click toggles Pause / Resume immediately!
                push_event(InputEvent::MenuCmd(IDM_PAUSE));
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = (wparam.0 & 0xFFFF) as usize;
            if cmd == IDM_EXIT {
                push_event(InputEvent::Quit);
                PostQuitMessage(0);
            } else {
                push_event(InputEvent::MenuCmd(cmd));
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
    size: u32,
}

impl LayeredSurface {
    unsafe fn new(size: u32) -> Self {
        let mem_dc = CreateCompatibleDC(HDC::default());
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
        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
            .expect("Failed to create DIBSection");
        assert!(!bits_ptr.is_null(), "CreateDIBSection returned null pixel buffer");
        SelectObject(mem_dc, bitmap);

        Self {
            mem_dc,
            bitmap,
            bits: bits_ptr as *mut u8,
            size,
        }
    }

    unsafe fn present(&mut self, hwnd: HWND, pixmap: &Pixmap, dst_x: i32, dst_y: i32) {
        let byte_len = (self.size as usize)
            .checked_mul(self.size as usize)
            .and_then(|n| n.checked_mul(4))
            .expect("Surface dimensions overflow");
        assert_eq!(pixmap.data().len(), byte_len, "Pixmap size mismatch");
        let dst = std::slice::from_raw_parts_mut(self.bits, byte_len);
        rgba_to_bgra(pixmap.data(), dst);

        let dst_pt = POINT { x: dst_x, y: dst_y };
        let src_pt = POINT { x: 0, y: 0 };
        let win_size = SIZE {
            cx: self.size as i32,
            cy: self.size as i32,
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

fn main() {
    let _ = EVENTS.set(Mutex::new(Vec::with_capacity(64)));
    let _ = CURRENT_COAT.set(Mutex::new(Coat::Black));
    let _ = CURRENT_SCALE.set(Mutex::new(SCALE_LARGE));
    let _ = CURRENT_PAUSED.set(Mutex::new(false));
    let _ = CURRENT_SHOW_DOT.set(Mutex::new(true));
    let _ = CURRENT_MANUAL_LOAD.set(Mutex::new(false));
    let _ = CURRENT_SHOW_BONES.set(Mutex::new(false));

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
        let class_name = w!("RustCatCursorOverlayClass");

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let ex_style = WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;

        // 1. Main Cat Overlay Window
        let hwnd = CreateWindowExW(
            ex_style,
            class_name,
            w!("Rust Cat Cursor"),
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

        // 2. Precision Cursor Hotspot Dot Window (tiny 22x22 click-through black dot with white ring)
        let dot_hwnd = CreateWindowExW(
            ex_style,
            class_name,
            w!("Rust Cat Cursor Dot"),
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

        let mut init_pt = POINT::default();
        let _ = GetCursorPos(&mut init_pt);

        let mut dot_surface = LayeredSurface::new(DOT_SIZE);
        let mut dot_pixmap = render_cursor_dot(DOT_SIZE, Coat::Black);
        dot_surface.present(
            dot_hwnd,
            &dot_pixmap,
            init_pt.x - (DOT_SIZE as i32) / 2,
            init_pt.y - (DOT_SIZE as i32) / 2,
        );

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
        let tip = "Neko (左鍵設定 / 右鍵暫停與繼續)";
        for (i, ch) in tip.encode_utf16().enumerate() {
            if i + 1 < nid.szTip.len() {
                nid.szTip[i] = ch;
            }
        }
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
        let mut surface = LayeredSurface::new(CANVAS_SIZE);
        let mut pixmap = Pixmap::new(CANVAS_SIZE, CANVAS_SIZE).expect("Failed to allocate pixmap");

        let mut last_dot_pos = (init_pt.x, init_pt.y);
        let mut last_tick = Instant::now();
        let mut hi_timer = HighResTimer::new();
        let mut running = true;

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
                            controller.on_mouse_move(Vec2::new(x as f32, y as f32));
                            latest_move = Some((x, y));
                        }
                    }
                    InputEvent::LeftDown => {
                        if !controller.paused {
                            controller.on_left_down();
                        }
                    }
                    InputEvent::LeftUp => {
                        controller.on_left_up();
                    }
                    InputEvent::Click(side) => {
                        if !controller.paused {
                            controller.on_click(side);
                        }
                    }
                    InputEvent::Wheel(delta) => {
                        if !controller.paused {
                            controller.on_wheel(delta);
                        }
                    }
                    InputEvent::VolumeKey(loud) => {
                        if !controller.paused {
                            controller.on_volume_key(loud);
                        }
                    }
                    InputEvent::MenuCmd(cmd) => match cmd {
                        IDM_PAUSE => {
                            controller.paused = !controller.paused;
                            if let Some(m) = CURRENT_PAUSED.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = controller.paused;
                                }
                            }
                            if controller.paused {
                                // Unhook global hooks completely while paused -> zero OS input overhead!
                                if let Some(mh) = mouse_hook.take() {
                                    let _ = UnhookWindowsHookEx(mh);
                                }
                                if let Some(kh) = kbd_hook.take() {
                                    let _ = UnhookWindowsHookEx(kh);
                                }
                                let _ = ShowWindow(hwnd, SW_HIDE);
                                let _ = ShowWindow(dot_hwnd, SW_HIDE);
                            } else {
                                // Re-install global hooks & re-sync cursor position on resume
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
                        IDM_TOGGLE_DOT => {
                            controller.show_dot = !controller.show_dot;
                            if let Some(m) = CURRENT_SHOW_DOT.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = controller.show_dot;
                                }
                            }
                            let _ = ShowWindow(
                                dot_hwnd,
                                if controller.show_dot && !controller.paused {
                                    SW_SHOWNOACTIVATE
                                } else {
                                    SW_HIDE
                                },
                            );
                        }
                        IDM_PREVIEW_LOAD => {
                            manual_loading = !manual_loading;
                            if let Some(m) = CURRENT_MANUAL_LOAD.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = manual_loading;
                                }
                            }
                            controller.set_system_loading(manual_loading);
                        }
                        IDM_TOGGLE_BONES => {
                            controller.show_bones = !controller.show_bones;
                            if let Some(m) = CURRENT_SHOW_BONES.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = controller.show_bones;
                                }
                            }
                        }
                        IDM_COAT_BLACK => {
                            controller.coat = Coat::Black;
                            coat_changed = true;
                            if let Some(m) = CURRENT_COAT.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = Coat::Black;
                                }
                            }
                        }
                        IDM_COAT_ORANGE => {
                            controller.coat = Coat::Orange;
                            coat_changed = true;
                            if let Some(m) = CURRENT_COAT.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = Coat::Orange;
                                }
                            }
                        }
                        IDM_COAT_WHITE => {
                            controller.coat = Coat::White;
                            coat_changed = true;
                            if let Some(m) = CURRENT_COAT.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = Coat::White;
                                }
                            }
                        }
                        IDM_COAT_CALICO => {
                            controller.coat = Coat::Calico;
                            coat_changed = true;
                            if let Some(m) = CURRENT_COAT.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = Coat::Calico;
                                }
                            }
                        }
                        IDM_SIZE_SMALL => {
                            controller.scale = SCALE_SMALL;
                            if let Some(m) = CURRENT_SCALE.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = SCALE_SMALL;
                                }
                            }
                        }
                        IDM_SIZE_MEDIUM => {
                            controller.scale = SCALE_MEDIUM;
                            if let Some(m) = CURRENT_SCALE.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = SCALE_MEDIUM;
                                }
                            }
                        }
                        IDM_SIZE_LARGE => {
                            controller.scale = SCALE_LARGE;
                            if let Some(m) = CURRENT_SCALE.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = SCALE_LARGE;
                                }
                            }
                        }
                        IDM_SIZE_XL => {
                            controller.scale = SCALE_XL;
                            if let Some(m) = CURRENT_SCALE.get() {
                                if let Ok(mut g) = m.lock() {
                                    *g = SCALE_XL;
                                }
                            }
                        }
                        _ => {}
                    },
                    InputEvent::Quit => {
                        running = false;
                    }
                }
            }

            if !running {
                break;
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
            // Releases timeEndPeriod(1) immediately when sleeping or paused -> full laptop battery savings!
            hi_timer.set_active(!controller.paused && !controller.is_sleeping());

            // Message-pump-aware wait: NEVER block WH_MOUSE_LL with thread::sleep!
            // When paused, sleep with INFINITE until a tray message wakes us (0% CPU, 0ms mouse lag).
            // When active/sleeping, wake immediately on any input message so OS mouse stays 1000Hz smooth.
            if controller.paused {
                let _ = MsgWaitForMultipleObjectsEx(
                    None,
                    INFINITE,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
            } else {
                let frame_budget = if controller.is_sleeping() {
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
                    // If sleeping and user just interacted, break immediately to wake cat up!
                    if controller.is_sleeping() {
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
        let _ = DestroyWindow(dot_hwnd);
        let _ = DestroyWindow(hwnd);
        if let Ok(h) = single_mutex {
            let _ = CloseHandle(h);
        }
    }
}
