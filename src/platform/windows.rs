use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;
use windows::core::w;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
    WPARAM,
};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW,
    MonitorFromPoint, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, UnregisterHotKey, HOT_KEY_MODIFIERS,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyWindow, DispatchMessageW, GetCursorInfo, GetCursorPos, GetSystemMetrics, LoadCursorW,
    LoadIconW, MsgWaitForMultipleObjectsEx, PeekMessageW, PostQuitMessage, RegisterClassExW,
    SetForegroundWindow, SetWindowPos, SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx,
    CS_HREDRAW, CS_VREDRAW, CURSORINFO, HC_ACTION, HHOOK, HICON, HWND_TOPMOST, ICONINFO,
    IDC_APPSTARTING, IDC_ARROW, IDC_WAIT, IDI_APPLICATION, MSG, MSLLHOOKSTRUCT,
    MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, SM_CXSMICON, SWP_NOACTIVATE, SWP_NOSIZE, SW_HIDE,
    SW_SHOW, SW_SHOWNOACTIVATE, WA_INACTIVE, WH_MOUSE_LL, WM_ACTIVATE, WM_CAPTURECHANGED,
    WM_DESTROY, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_USER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use crate::math::Vec2;
use crate::render::{default_slot_rgb, render_paw_icon, rgba_to_bgra};
use crate::species::appearance::{hsv_to_rgb, rgb_to_hsv, ColorSlot};
use crate::species::cat::{CatController, SCALE_LARGE};
use crate::species::red_panda::RedPandaController;
use crate::species::shark::{SharkController, SharkVariant};
use crate::species::sparrow::{SparrowController, SparrowVariant};
use crate::species::{CompanionSpecies, PawSide, SoundCue, SpeciesKind};
use crate::ui::{
    hit_test, hsv_t_from_x, render_panel, slider_scale_from_x, species_style_count, DragMode, Lang,
    PanelState, PanelTab, PanelTarget, PANEL_H, PANEL_W, QUICK_SWATCHES,
};

use super::audio::SoundBank;
use super::config::{load_settings, save_settings, SavedSettings};
use super::surface::{HighResTimer, LayeredSurface};
use super::volume::VolumeMonitor;

const CANVAS_SIZE: u32 = 320;
const DOT_SIZE: u32 = 24;
const WM_TRAY: u32 = WM_USER + 1;
const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_F9: u32 = 0x78;
const HOTKEY_TOGGLE_PANEL: i32 = 1;

fn desired_canvas_size(scale: f32) -> u32 {
    let raw = (256.0 * scale.max(1.0)).ceil() as u32;
    let clamped = raw.clamp(CANVAS_SIZE, 2240);
    (clamped + 63) & !63
}

fn detect_default_lang() -> Lang {
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    match lang_id {
        0x0404 | 0x0C04 | 0x1404 | 0x7C04 => Lang::ZhTw,
        0x0411 => Lang::Ja,
        _ => Lang::En,
    }
}

fn tray_tip_for(lang: Lang) -> &'static str {
    match lang {
        Lang::ZhTw => "にゃんタッチ (左鍵 / F9 設定面板 · 右鍵暫停與繼續)",
        Lang::En => "にゃんタッチ NyanTouch (Left / F9: Settings · Right: Pause)",
        Lang::Ja => "にゃんタッチ (左クリック / F9: 設定 · 右クリック: 一時停止)",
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
    PanelKey(u32),
    Quit,
}

static EVENTS: OnceLock<Mutex<Vec<InputEvent>>> = OnceLock::new();
const MAX_QUEUED_EVENTS: usize = 2048;

fn push_event(ev: InputEvent) {
    if let Some(m) = EVENTS.get() {
        if let Ok(mut q) = m.lock() {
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
            WM_MOUSEMOVE => push_event(InputEvent::Move(info.pt.x, info.pt.y)),
            WM_LBUTTONDOWN => push_event(InputEvent::LeftDown),
            WM_LBUTTONUP => push_event(InputEvent::LeftUp),
            WM_RBUTTONDOWN => push_event(InputEvent::Click(PawSide::Right)),
            WM_MBUTTONDOWN => push_event(InputEvent::Click(PawSide::Both)),
            WM_MOUSEWHEEL => {
                let delta = ((info.mouseData >> 16) as i16) as i32;
                push_event(InputEvent::Wheel(delta));
            }
            _ => {}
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
                push_event(InputEvent::TogglePause);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_TOGGLE_PANEL {
                push_event(InputEvent::TogglePanel);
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
            let vk = wparam.0 as u32;
            push_event(InputEvent::PanelKey(vk));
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

unsafe fn create_paw_tray_icon() -> Option<HICON> {
    let sm = GetSystemMetrics(SM_CXSMICON).max(16) as u32;
    let size = (sm * 2).clamp(32, 64);
    let pm = render_paw_icon(size, false);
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

unsafe fn compute_panel_pos(anchor: POINT, phys_w: i32, phys_h: i32) -> (i32, i32) {
    let mon = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(mon, &mut mi).as_bool() {
        let w = mi.rcWork;
        let px = (anchor.x - phys_w / 2).clamp(w.left + 8, (w.right - phys_w - 8).max(w.left + 8));
        let py = if anchor.y > (w.top + w.bottom) / 2 {
            (w.bottom - phys_h - 8).max(w.top + 8)
        } else {
            (w.top + 8).min((w.bottom - phys_h - 8).max(w.top + 8))
        };
        (px, py)
    } else {
        (anchor.x - phys_w, anchor.y - phys_h)
    }
}

unsafe fn query_dpi_scale_at(anchor: POINT, fallback_hwnd: HWND) -> f32 {
    let mon = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
    let mut dpi_x = 0u32;
    let mut dpi_y = 0u32;
    if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() && dpi_x > 0 {
        return (dpi_x as f32 / 96.0).clamp(1.0, 2.5);
    }
    let dpi = GetDpiForWindow(fallback_hwnd);
    if dpi == 0 {
        1.0
    } else {
        (dpi as f32 / 96.0).clamp(1.0, 2.5)
    }
}

fn save_panel_settings(panel: &PanelState) {
    save_settings(&SavedSettings {
        lang: panel.lang,
        species: panel.species,
        coat: panel.coat,
        shark_variant: panel.shark_variant,
        sparrow_variant: panel.sparrow_variant,
        drag_style: panel.drag_style,
        scale: panel.scale,
        show_dot: panel.show_dot,
        sound_enabled: panel.sound_enabled,
        appearance: panel.appearance,
    });
}

/// Authoritative one-way sync from live runtime state (`pet`, `sound_enabled`, `manual_loading`)
/// into `PanelState` so the floating menu can NEVER drift out of sync with the running companion.
fn sync_panel_state(
    panel: &mut PanelState,
    pet: &ActivePet,
    sound_enabled: bool,
    manual_loading: bool,
) {
    panel.species = pet.active().kind();
    panel.coat = pet.cat.coat;
    panel.shark_variant = pet.shark_variant;
    panel.sparrow_variant = pet.sparrow_variant;
    panel.drag_style = pet.cat.drag_style;
    panel.appearance = pet.cat.appearance;
    if !panel.editing_size {
        panel.scale = pet.active().scale();
    }
    panel.paused = pet.active().paused();
    panel.show_dot = pet.active().show_dot();
    panel.sound_enabled = sound_enabled;
    panel.manual_load = manual_loading;
    panel.show_bones = pet.active().show_bones();
}

enum NonCatSpecies {
    Shark(SharkController),
    RedPanda(RedPandaController),
    Sparrow(SparrowController),
}

struct ActivePet {
    cat: CatController,
    other: Option<NonCatSpecies>,
    shark_variant: SharkVariant,
    sparrow_variant: SparrowVariant,
}

impl ActivePet {
    fn new(start_pos: Vec2) -> Self {
        Self {
            cat: CatController::new(start_pos),
            other: None,
            shark_variant: SharkVariant::Classic,
            sparrow_variant: SparrowVariant::TreeSparrow,
        }
    }

    #[inline]
    fn active(&self) -> &dyn CompanionSpecies {
        match self.other {
            Some(NonCatSpecies::Shark(ref s)) => s,
            Some(NonCatSpecies::RedPanda(ref r)) => r,
            Some(NonCatSpecies::Sparrow(ref b)) => b,
            None => &self.cat,
        }
    }

    #[inline]
    fn active_mut(&mut self) -> &mut dyn CompanionSpecies {
        match self.other {
            Some(NonCatSpecies::Shark(ref mut s)) => s,
            Some(NonCatSpecies::RedPanda(ref mut r)) => r,
            Some(NonCatSpecies::Sparrow(ref mut b)) => b,
            None => &mut self.cat,
        }
    }

    fn set_shark_variant(&mut self, variant: SharkVariant) {
        self.shark_variant = variant;
        if let Some(NonCatSpecies::Shark(ref mut s)) = self.other {
            s.set_variant(variant);
        }
    }

    fn set_sparrow_variant(&mut self, variant: SparrowVariant) {
        self.sparrow_variant = variant;
        if let Some(NonCatSpecies::Sparrow(ref mut b)) = self.other {
            b.set_variant(variant);
        }
    }

    fn switch_to(&mut self, kind: SpeciesKind, cursor: Vec2, manual_loading: bool) {
        if self.active().kind() == kind {
            return;
        }
        let scale = self.active().scale();
        let paused = self.active().paused();
        let show_dot = self.active().show_dot();
        let show_bones = self.active().show_bones();

        match kind {
            SpeciesKind::Cat => {
                self.other = None;
                self.cat.pos = cursor.add(Vec2::new(-54.0, -16.0));
                self.cat.cursor = cursor;
                self.cat.scale = scale;
                self.cat.paused = paused;
                self.cat.show_dot = show_dot;
                self.cat.show_bones = show_bones;
                self.cat.set_system_loading(manual_loading);
            }
            SpeciesKind::Shark => {
                let mut s = SharkController::new(cursor);
                s.set_variant(self.shark_variant);
                s.set_scale(scale);
                s.set_paused(paused);
                s.set_show_dot(show_dot);
                s.set_show_bones(show_bones);
                s.set_system_loading(manual_loading);
                s.on_mouse_move(cursor);
                self.other = Some(NonCatSpecies::Shark(s));
            }
            SpeciesKind::RedPanda => {
                let mut r = RedPandaController::new(cursor);
                r.set_scale(scale);
                r.set_paused(paused);
                r.set_show_dot(show_dot);
                r.set_show_bones(show_bones);
                r.set_system_loading(manual_loading);
                r.on_mouse_move(cursor);
                self.other = Some(NonCatSpecies::RedPanda(r));
            }
            SpeciesKind::Sparrow => {
                let mut b = SparrowController::new(cursor);
                b.set_variant(self.sparrow_variant);
                b.set_scale(scale);
                b.set_paused(paused);
                b.set_show_dot(show_dot);
                b.set_show_bones(show_bones);
                b.set_system_loading(manual_loading);
                b.on_mouse_move(cursor);
                self.other = Some(NonCatSpecies::Sparrow(b));
            }
        }
    }
}

pub fn run() {
    let default_lang = detect_default_lang();
    let loaded_cfg = load_settings(default_lang);
    let current_lang = loaded_cfg.as_ref().map(|c| c.lang).unwrap_or(default_lang);
    let _ = EVENTS.set(Mutex::new(Vec::with_capacity(64)));

    unsafe {
        let single_mutex = CreateMutexW(None, false, w!("Local\\NyanTouchSingleInstance_v1"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = single_mutex {
                let _ = CloseHandle(h);
            }
            return;
        }

        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let overlay_class = w!("NyanTouchOverlayClass");
        let panel_class = w!("NyanTouchSettingsPanelClass");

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

        let hwnd = CreateWindowExW(
            overlay_ex,
            overlay_class,
            w!("にゃんタッチ"),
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

        // Register global F9 hotkey via official Win32 RegisterHotKey (zero keyboard hooks!)
        let _ = RegisterHotKey(hwnd, HOTKEY_TOGGLE_PANEL, HOT_KEY_MODIFIERS(0), VK_F9);

        let dot_hwnd = CreateWindowExW(
            overlay_ex,
            overlay_class,
            w!("にゃんタッチ Dot"),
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

        let panel_ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let panel_hwnd = CreateWindowExW(
            panel_ex,
            panel_class,
            w!("にゃんタッチ Settings"),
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

        let init_cursor = Vec2::new(init_pt.x as f32, init_pt.y as f32);
        let mut pet = ActivePet::new(init_cursor);
        let mut sound_enabled = false;
        let mut initial_species = SpeciesKind::Cat;
        if let Some(cfg) = loaded_cfg {
            pet.cat.coat = cfg.coat;
            pet.cat.drag_style = cfg.drag_style;
            pet.cat.scale = cfg.scale;
            pet.cat.show_dot = cfg.show_dot;
            pet.cat.appearance = cfg.appearance;
            sound_enabled = cfg.sound_enabled;
            initial_species = cfg.species;
            pet.shark_variant = cfg.shark_variant;
            pet.sparrow_variant = cfg.sparrow_variant;
        }
        if initial_species != SpeciesKind::Cat {
            pet.switch_to(initial_species, init_cursor, false);
        }
        let mut sound_bank = SoundBank::new(sound_enabled);

        if !pet.active().show_dot() {
            let _ = ShowWindow(dot_hwnd, SW_HIDE);
        }

        let mut dot_surface = LayeredSurface::new(DOT_SIZE, DOT_SIZE);
        let mut dot_pixmap = pet.active().render_cursor_dot(DOT_SIZE);
        dot_surface.present(
            dot_hwnd,
            &dot_pixmap,
            init_pt.x - (DOT_SIZE as i32) / 2,
            init_pt.y - (DOT_SIZE as i32) / 2,
        );

        let mut panel_dpi = query_dpi_scale_at(init_pt, panel_hwnd);
        let mut panel_phys_w = ((PANEL_W as f32) * panel_dpi).round() as u32;
        let mut panel_phys_h = ((PANEL_H as f32) * panel_dpi).round() as u32;
        let mut panel_surface = LayeredSurface::new(panel_phys_w, panel_phys_h);
        let mut panel_pixmap =
            Pixmap::new(panel_phys_w, panel_phys_h).expect("Failed to allocate panel pixmap");
        let mut panel_open = false;
        let mut panel_pos = (0i32, 0i32);
        let mut last_panel_close = Instant::now() - Duration::from_secs(10);

        let custom_icon = create_paw_tray_icon();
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

        // Global Mouse Hook ONLY (ZERO WH_KEYBOARD_LL keyboard hooks!)
        let mut mouse_hook: Option<HHOOK> =
            SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), hinst, 0).ok();

        // Windows Core Audio IAudioEndpointVolumeCallback for zero-keyboard-hook volume detection!
        let _volume_monitor = VolumeMonitor::start(|loud| {
            push_event(InputEvent::VolumeKey(loud));
        });

        let h_wait = LoadCursorW(None, IDC_WAIT).ok();
        let h_appstarting = LoadCursorW(None, IDC_APPSTARTING).ok();
        let mut last_cursor_poll = Instant::now();
        let mut manual_loading = false;

        let mut panel_state = PanelState {
            lang: current_lang,
            lang_menu_open: false,
            radial_species: None,
            tab: PanelTab::General,
            species: pet.active().kind(),
            coat: pet.cat.coat,
            shark_variant: pet.shark_variant,
            sparrow_variant: pet.sparrow_variant,
            drag_style: pet.cat.drag_style,
            appearance: pet.cat.appearance,
            active_slot: ColorSlot::Fur,
            hsv: (0.0, 0.0, 0.0),
            scale: pet.active().scale(),
            editing_size: false,
            size_input_buf: [0; 4],
            size_input_len: 0,
            paused: pet.active().paused(),
            show_dot: pet.active().show_dot(),
            sound_enabled,
            manual_load: manual_loading,
            show_bones: pet.active().show_bones(),
            hover: PanelTarget::None,
            drag: DragMode::None,
        };
        panel_state.sync_hsv_from_active();
        let mut panel_dirty = false;
        let mut panel_drag_offset = (0i32, 0i32);

        let mut canvas_size = desired_canvas_size(pet.active().scale());
        let mut surface = LayeredSurface::new(canvas_size, canvas_size);
        let mut pixmap = Pixmap::new(canvas_size, canvas_size).expect("Failed to allocate pixmap");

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
            let mut appearance_changed = false;

            let cursor_in_panel =
                |pt: (i32, i32), open: bool, ppos: (i32, i32), pw: u32, ph: u32| -> bool {
                    open && pt.0 >= ppos.0
                        && pt.0 <= ppos.0 + pw as i32
                        && pt.1 >= ppos.1
                        && pt.1 <= ppos.1 + ph as i32
                };

            for ev in drained {
                match ev {
                    InputEvent::Move(x, y) => {
                        if !pet.active().paused() {
                            latest_move = Some((x, y));
                            if panel_state.drag == DragMode::None {
                                pet.active_mut().on_mouse_move(Vec2::new(x as f32, y as f32));
                            }
                        }
                    }
                    InputEvent::LeftDown => {
                        let cur = latest_move.unwrap_or(last_dot_pos);
                        if !pet.active().paused()
                            && panel_state.drag == DragMode::None
                            && !cursor_in_panel(cur, panel_open, panel_pos, panel_phys_w, panel_phys_h)
                        {
                            pet.active_mut().on_left_down();
                        }
                    }
                    InputEvent::LeftUp => pet.active_mut().on_left_up(),
                    InputEvent::Click(side) => {
                        let cur = latest_move.unwrap_or(last_dot_pos);
                        if !pet.active().paused()
                            && !cursor_in_panel(cur, panel_open, panel_pos, panel_phys_w, panel_phys_h)
                        {
                            pet.active_mut().on_click(side);
                        }
                    }
                    InputEvent::Wheel(delta) => {
                        let cur = latest_move.unwrap_or(last_dot_pos);
                        if !pet.active().paused()
                            && !cursor_in_panel(cur, panel_open, panel_pos, panel_phys_w, panel_phys_h)
                        {
                            pet.active_mut().on_wheel(delta);
                        }
                    }
                    InputEvent::VolumeKey(loud) => {
                        if !pet.active().paused() {
                            pet.active_mut().on_volume_key(loud);
                        }
                    }
                    InputEvent::TogglePause => {
                        let next_paused = !pet.active().paused();
                        pet.active_mut().set_paused(next_paused);
                        sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                        panel_dirty = true;
                        if next_paused {
                            if let Some(mh) = mouse_hook.take() {
                                let _ = UnhookWindowsHookEx(mh);
                            }
                            sound_bank.stop();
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
                            let mut cur_pt = POINT::default();
                            if GetCursorPos(&mut cur_pt).is_ok() {
                                pet.active_mut().on_mouse_move(Vec2::new(
                                    cur_pt.x as f32,
                                    cur_pt.y as f32,
                                ));
                                latest_move = Some((cur_pt.x, cur_pt.y));
                                last_dot_pos = (cur_pt.x, cur_pt.y);
                                if pet.active().show_dot() {
                                    let _ = SetWindowPos(
                                        dot_hwnd,
                                        HWND_TOPMOST,
                                        cur_pt.x - (DOT_SIZE as i32) / 2,
                                        cur_pt.y - (DOT_SIZE as i32) / 2,
                                        0,
                                        0,
                                        SWP_NOSIZE | SWP_NOACTIVATE,
                                    );
                                }
                            }
                            last_tick = Instant::now();
                            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                            let _ = ShowWindow(
                                dot_hwnd,
                                if pet.active().show_dot() {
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
                            panel_state.lang_menu_open = false;
                            panel_state.radial_species = None;
                            if let Some(new_scale) = panel_state.commit_size_edit() {
                                pet.active_mut().set_scale(new_scale);
                                sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                save_panel_settings(&panel_state);
                            }
                            panel_state.drag = DragMode::None;
                            panel_state.hover = PanelTarget::None;
                            last_panel_close = Instant::now();
                            let _ = ShowWindow(panel_hwnd, SW_HIDE);
                        } else if last_panel_close.elapsed() > Duration::from_millis(200) {
                            let mut pt = POINT::default();
                            let _ = GetCursorPos(&mut pt);

                            let new_dpi = query_dpi_scale_at(pt, panel_hwnd);
                            let new_w = ((PANEL_W as f32) * new_dpi).round() as u32;
                            let new_h = ((PANEL_H as f32) * new_dpi).round() as u32;
                            if new_w != panel_phys_w || new_h != panel_phys_h {
                                panel_dpi = new_dpi;
                                panel_phys_w = new_w;
                                panel_phys_h = new_h;
                                panel_surface = LayeredSurface::new(panel_phys_w, panel_phys_h);
                                panel_pixmap = Pixmap::new(panel_phys_w, panel_phys_h)
                                    .expect("Failed to resize panel pixmap");
                            }

                            panel_pos =
                                compute_panel_pos(pt, panel_phys_w as i32, panel_phys_h as i32);
                            panel_state.lang_menu_open = false;
                            panel_state.radial_species = None;
                            panel_state.cancel_size_edit();
                            panel_state.hover = PanelTarget::None;
                            panel_state.drag = DragMode::None;
                            sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                            panel_state.sync_hsv_from_active();
                            panel_open = true;
                            render_panel(&mut panel_pixmap, &panel_state, panel_dpi);
                            panel_surface.present(
                                panel_hwnd,
                                &panel_pixmap,
                                panel_pos.0,
                                panel_pos.1,
                            );
                            let _ = ShowWindow(panel_hwnd, SW_SHOW);
                            let _ = SetForegroundWindow(panel_hwnd);
                            panel_dirty = false;
                        }
                    }
                    InputEvent::PanelClose => {
                        if panel_open {
                            panel_open = false;
                            panel_state.lang_menu_open = false;
                            panel_state.radial_species = None;
                            if let Some(new_scale) = panel_state.commit_size_edit() {
                                pet.active_mut().set_scale(new_scale);
                                sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                save_panel_settings(&panel_state);
                            }
                            panel_state.drag = DragMode::None;
                            panel_state.hover = PanelTarget::None;
                            last_panel_close = Instant::now();
                            let _ = ShowWindow(panel_hwnd, SW_HIDE);
                        }
                    }
                    InputEvent::PanelHover(px, py) => {
                        if panel_open {
                            let lx = px / panel_dpi;
                            let ly = py / panel_dpi;
                            match panel_state.drag {
                                DragMode::MovePanel => {
                                    let mut cur_pt = POINT::default();
                                    if GetCursorPos(&mut cur_pt).is_ok() {
                                        let nx = cur_pt.x - panel_drag_offset.0;
                                        let ny = cur_pt.y - panel_drag_offset.1;
                                        if (nx, ny) != panel_pos {
                                            panel_pos = (nx, ny);
                                            let _ = SetWindowPos(
                                                panel_hwnd,
                                                HWND_TOPMOST,
                                                panel_pos.0,
                                                panel_pos.1,
                                                0,
                                                0,
                                                SWP_NOSIZE | SWP_NOACTIVATE,
                                            );
                                        }
                                    }
                                }
                                DragMode::Size => {
                                    let new_scale = slider_scale_from_x(lx);
                                    if (new_scale - pet.active().scale()).abs() > 0.002 {
                                        pet.active_mut().set_scale(new_scale);
                                        sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                        panel_dirty = true;
                                    }
                                }
                                DragMode::Hue => {
                                    panel_state.hsv.0 = hsv_t_from_x(lx) * 360.0;
                                    let rgb = hsv_to_rgb(
                                        panel_state.hsv.0,
                                        panel_state.hsv.1,
                                        panel_state.hsv.2,
                                    );
                                    pet.cat.appearance.colors.set(panel_state.active_slot, Some(rgb));
                                    panel_state.appearance = pet.cat.appearance;
                                    if pet.active().kind() != SpeciesKind::Cat {
                                        let cur = Vec2::new(last_dot_pos.0 as f32, last_dot_pos.1 as f32);
                                        pet.switch_to(SpeciesKind::Cat, cur, manual_loading);
                                        panel_state.species = SpeciesKind::Cat;
                                    }
                                    appearance_changed = true;
                                    panel_dirty = true;
                                }
                                DragMode::Sat => {
                                    panel_state.hsv.1 = hsv_t_from_x(lx);
                                    let rgb = hsv_to_rgb(
                                        panel_state.hsv.0,
                                        panel_state.hsv.1,
                                        panel_state.hsv.2,
                                    );
                                    pet.cat.appearance.colors.set(panel_state.active_slot, Some(rgb));
                                    panel_state.appearance = pet.cat.appearance;
                                    if pet.active().kind() != SpeciesKind::Cat {
                                        let cur = Vec2::new(last_dot_pos.0 as f32, last_dot_pos.1 as f32);
                                        pet.switch_to(SpeciesKind::Cat, cur, manual_loading);
                                        panel_state.species = SpeciesKind::Cat;
                                    }
                                    appearance_changed = true;
                                    panel_dirty = true;
                                }
                                DragMode::Val => {
                                    panel_state.hsv.2 = hsv_t_from_x(lx);
                                    let rgb = hsv_to_rgb(
                                        panel_state.hsv.0,
                                        panel_state.hsv.1,
                                        panel_state.hsv.2,
                                    );
                                    pet.cat.appearance.colors.set(panel_state.active_slot, Some(rgb));
                                    panel_state.appearance = pet.cat.appearance;
                                    if pet.active().kind() != SpeciesKind::Cat {
                                        let cur = Vec2::new(last_dot_pos.0 as f32, last_dot_pos.1 as f32);
                                        pet.switch_to(SpeciesKind::Cat, cur, manual_loading);
                                        panel_state.species = SpeciesKind::Cat;
                                    }
                                    appearance_changed = true;
                                    panel_dirty = true;
                                }
                                DragMode::None | DragMode::Radial => {
                                    let h = hit_test(
                                        lx,
                                        ly,
                                        panel_state.tab,
                                        panel_state.species,
                                        panel_state.lang_menu_open,
                                        panel_state.radial_species,
                                    );
                                    if h != panel_state.hover {
                                        panel_state.hover = h;
                                        panel_dirty = true;
                                    }
                                }
                            }
                        }
                    }
                    InputEvent::PanelDown(px, py) => {
                        if panel_open {
                            let lx = px / panel_dpi;
                            let ly = py / panel_dpi;
                            let target = hit_test(
                                lx,
                                ly,
                                panel_state.tab,
                                panel_state.species,
                                panel_state.lang_menu_open,
                                panel_state.radial_species,
                            );
                            panel_state.hover = target;
                            if panel_state.editing_size && target != PanelTarget::SizeInput {
                                if let Some(new_scale) = panel_state.commit_size_edit() {
                                    pet.active_mut().set_scale(new_scale);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    save_panel_settings(&panel_state);
                                }
                                panel_dirty = true;
                            }
                            let cur_vec = Vec2::new(last_dot_pos.0 as f32, last_dot_pos.1 as f32);
                            match target {
                                PanelTarget::HeaderDrag => {
                                    let mut cur_pt = POINT::default();
                                    if GetCursorPos(&mut cur_pt).is_ok() {
                                        panel_drag_offset = (cur_pt.x - panel_pos.0, cur_pt.y - panel_pos.1);
                                        panel_state.drag = DragMode::MovePanel;
                                        panel_dirty = true;
                                    }
                                }
                                PanelTarget::LangBtn => {
                                    panel_state.lang_menu_open = !panel_state.lang_menu_open;
                                    panel_dirty = true;
                                }
                                PanelTarget::LangOption(lang) => {
                                    panel_state.lang = lang;
                                    panel_state.lang_menu_open = false;
                                    set_tray_tip(&mut nid, tray_tip_for(panel_state.lang));
                                    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::Tab(t) => {
                                    panel_state.tab = t;
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    panel_state.sync_hsv_from_active();
                                    panel_dirty = true;
                                }
                                PanelTarget::OutsideCard => {
                                    push_event(InputEvent::PanelClose);
                                }
                                PanelTarget::RadialHub | PanelTarget::RadialDismiss => {
                                    panel_state.radial_species = None;
                                    panel_state.hover = PanelTarget::None;
                                    panel_dirty = true;
                                }
                                PanelTarget::Species(sp) => {
                                    pet.switch_to(sp, cur_vec, manual_loading);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    if species_style_count(sp) > 1 {
                                        panel_state.radial_species = Some(sp);
                                        panel_state.drag = DragMode::Radial;
                                        panel_state.hover = PanelTarget::RadialHub;
                                    } else {
                                        panel_state.radial_species = None;
                                    }
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::Coat(c) => {
                                    // Selecting a preset coat clears custom fur/stripe/bib overrides so the chosen coat shows immediately,
                                    // while preserving the user's custom eye style & eye colors!
                                    if pet.cat.coat != c {
                                        pet.cat.appearance.colors.fur = None;
                                        pet.cat.appearance.colors.stripe = None;
                                        pet.cat.appearance.colors.bib = None;
                                    }
                                    pet.cat.coat = c;
                                    pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                    panel_state.radial_species = None;
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    panel_state.sync_hsv_from_active();
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::SharkVariantBtn(sv) => {
                                    pet.set_shark_variant(sv);
                                    pet.switch_to(SpeciesKind::Shark, cur_vec, manual_loading);
                                    panel_state.radial_species = None;
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::SparrowVariantBtn(bv) => {
                                    pet.set_sparrow_variant(bv);
                                    pet.switch_to(SpeciesKind::Sparrow, cur_vec, manual_loading);
                                    panel_state.radial_species = None;
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::SizeInput => {
                                    panel_state.start_size_edit();
                                    panel_dirty = true;
                                }
                                PanelTarget::SizeReset => {
                                    if (pet.active().scale() - SCALE_LARGE).abs() >= 0.025 {
                                        panel_state.cancel_size_edit();
                                        pet.active_mut().set_scale(SCALE_LARGE);
                                        sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                        save_panel_settings(&panel_state);
                                        panel_dirty = true;
                                    }
                                }
                                PanelTarget::SizeSlider => {
                                    panel_state.drag = DragMode::Size;
                                    let new_scale = slider_scale_from_x(lx);
                                    pet.active_mut().set_scale(new_scale);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    panel_dirty = true;
                                }
                                PanelTarget::DragStyleBtn(ds) => {
                                    pet.cat.drag_style = ds;
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::ToggleDot => {
                                    let next_dot = !pet.active().show_dot();
                                    pet.active_mut().set_show_dot(next_dot);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    if next_dot && !pet.active().paused() {
                                        let _ = SetWindowPos(
                                            dot_hwnd,
                                            HWND_TOPMOST,
                                            last_dot_pos.0 - (DOT_SIZE as i32) / 2,
                                            last_dot_pos.1 - (DOT_SIZE as i32) / 2,
                                            0,
                                            0,
                                            SWP_NOSIZE | SWP_NOACTIVATE,
                                        );
                                        let _ = ShowWindow(dot_hwnd, SW_SHOWNOACTIVATE);
                                    } else {
                                        let _ = ShowWindow(dot_hwnd, SW_HIDE);
                                    }
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::ToggleSound => {
                                    sound_bank.enabled = !sound_bank.enabled;
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    if sound_bank.enabled {
                                        let preview_cue = match pet.active().kind() {
                                            SpeciesKind::Sparrow => SoundCue::Chirp,
                                            _ => SoundCue::Meow,
                                        };
                                        sound_bank.play(preview_cue);
                                    } else {
                                        sound_bank.stop();
                                    }
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::ToggleLoad => {
                                    manual_loading = !manual_loading;
                                    pet.active_mut().set_system_loading(manual_loading);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    panel_dirty = true;
                                }
                                PanelTarget::ToggleBones => {
                                    let next_bones = !pet.active().show_bones();
                                    pet.active_mut().set_show_bones(next_bones);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    panel_dirty = true;
                                }
                                PanelTarget::SyncEyesBtn => {
                                    let src_rgb = match panel_state.active_slot {
                                        ColorSlot::EyeR => pet
                                            .cat
                                            .appearance
                                            .colors
                                            .eye_r
                                            .unwrap_or_else(|| default_slot_rgb(pet.cat.coat, ColorSlot::EyeR)),
                                        _ => pet
                                            .cat
                                            .appearance
                                            .colors
                                            .eye_l
                                            .or(pet.cat.appearance.colors.eye_r)
                                            .unwrap_or_else(|| default_slot_rgb(pet.cat.coat, ColorSlot::EyeL)),
                                    };
                                    pet.cat.appearance.colors.eye_l = Some(src_rgb);
                                    pet.cat.appearance.colors.eye_r = Some(src_rgb);
                                    pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    panel_state.sync_hsv_from_active();
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::EyeShapeBtn(sh) => {
                                    pet.cat.appearance.eye_style.shape = sh;
                                    pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::EyeFillBtn(fl) => {
                                    pet.cat.appearance.eye_style.fill = fl;
                                    pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::ColorSlotBtn(slot) => {
                                    panel_state.active_slot = slot;
                                    panel_state.sync_hsv_from_active();
                                    panel_dirty = true;
                                }
                                PanelTarget::Swatch(idx) => {
                                    if let Some(&rgb) = QUICK_SWATCHES.get(idx) {
                                        pet.cat
                                            .appearance
                                            .colors
                                            .set(panel_state.active_slot, Some(rgb));
                                        pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                        sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                        panel_state.hsv = rgb_to_hsv(rgb);
                                        appearance_changed = true;
                                        save_panel_settings(&panel_state);
                                        panel_dirty = true;
                                    }
                                }
                                PanelTarget::HueSlider => {
                                    panel_state.drag = DragMode::Hue;
                                    panel_state.hsv.0 = hsv_t_from_x(lx) * 360.0;
                                    let rgb = hsv_to_rgb(
                                        panel_state.hsv.0,
                                        panel_state.hsv.1,
                                        panel_state.hsv.2,
                                    );
                                    pet.cat.appearance.colors.set(panel_state.active_slot, Some(rgb));
                                    pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    appearance_changed = true;
                                    panel_dirty = true;
                                }
                                PanelTarget::SatSlider => {
                                    panel_state.drag = DragMode::Sat;
                                    panel_state.hsv.1 = hsv_t_from_x(lx);
                                    let rgb = hsv_to_rgb(
                                        panel_state.hsv.0,
                                        panel_state.hsv.1,
                                        panel_state.hsv.2,
                                    );
                                    pet.cat.appearance.colors.set(panel_state.active_slot, Some(rgb));
                                    pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    appearance_changed = true;
                                    panel_dirty = true;
                                }
                                PanelTarget::ValSlider => {
                                    panel_state.drag = DragMode::Val;
                                    panel_state.hsv.2 = hsv_t_from_x(lx);
                                    let rgb = hsv_to_rgb(
                                        panel_state.hsv.0,
                                        panel_state.hsv.1,
                                        panel_state.hsv.2,
                                    );
                                    pet.cat.appearance.colors.set(panel_state.active_slot, Some(rgb));
                                    pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    appearance_changed = true;
                                    panel_dirty = true;
                                }
                                PanelTarget::SavePresetBtn => {
                                    pet.cat.appearance.save_current_as_preset();
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::ApplyPresetBtn => {
                                    if pet.cat.appearance.apply_saved_preset() {
                                        pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                        sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                        panel_state.sync_hsv_from_active();
                                        appearance_changed = true;
                                        save_panel_settings(&panel_state);
                                        panel_dirty = true;
                                    }
                                }
                                PanelTarget::ResetColorsBtn => {
                                    pet.cat.appearance.reset_colors();
                                    pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    panel_state.sync_hsv_from_active();
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                    panel_dirty = true;
                                }
                                PanelTarget::PauseBtn => push_event(InputEvent::TogglePause),
                                PanelTarget::ExitBtn => running = false,
                                PanelTarget::None => {
                                    if panel_state.lang_menu_open {
                                        panel_state.lang_menu_open = false;
                                        panel_dirty = true;
                                    }
                                }
                            }
                        }
                    }
                    InputEvent::PanelUp => {
                        if panel_state.drag == DragMode::Radial {
                            panel_state.drag = DragMode::None;
                            let cur_vec = Vec2::new(last_dot_pos.0 as f32, last_dot_pos.1 as f32);
                            match panel_state.hover {
                                PanelTarget::Coat(c) => {
                                    if pet.cat.coat != c {
                                        pet.cat.appearance.colors.fur = None;
                                        pet.cat.appearance.colors.stripe = None;
                                        pet.cat.appearance.colors.bib = None;
                                    }
                                    pet.cat.coat = c;
                                    pet.switch_to(SpeciesKind::Cat, cur_vec, manual_loading);
                                    panel_state.radial_species = None;
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    panel_state.sync_hsv_from_active();
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                }
                                PanelTarget::SharkVariantBtn(sv) => {
                                    pet.set_shark_variant(sv);
                                    pet.switch_to(SpeciesKind::Shark, cur_vec, manual_loading);
                                    panel_state.radial_species = None;
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                }
                                PanelTarget::SparrowVariantBtn(bv) => {
                                    pet.set_sparrow_variant(bv);
                                    pet.switch_to(SpeciesKind::Sparrow, cur_vec, manual_loading);
                                    panel_state.radial_species = None;
                                    sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                    appearance_changed = true;
                                    save_panel_settings(&panel_state);
                                }
                                PanelTarget::RadialDismiss => {
                                    panel_state.radial_species = None;
                                }
                                _ => {
                                    // Simple click-release on the species button keeps the radial wheel open!
                                }
                            }
                            panel_dirty = true;
                        } else if panel_state.drag != DragMode::None {
                            let was_move = panel_state.drag == DragMode::MovePanel;
                            panel_state.drag = DragMode::None;
                            if !was_move {
                                sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                save_panel_settings(&panel_state);
                            }
                            panel_dirty = true;
                        }
                    }
                    InputEvent::PanelKey(vk) => {
                        if panel_open {
                            if panel_state.editing_size {
                                match vk {
                                    0x30..=0x39 => {
                                        panel_state.push_size_digit(vk as u8);
                                        panel_dirty = true;
                                    }
                                    0x60..=0x69 => {
                                        panel_state.push_size_digit((vk - 0x60) as u8 + b'0');
                                        panel_dirty = true;
                                    }
                                    VK_BACK => {
                                        panel_state.pop_size_digit();
                                        panel_dirty = true;
                                    }
                                    VK_RETURN => {
                                        if let Some(new_scale) = panel_state.commit_size_edit() {
                                            pet.active_mut().set_scale(new_scale);
                                            sync_panel_state(&mut panel_state, &pet, sound_bank.enabled, manual_loading);
                                            save_panel_settings(&panel_state);
                                        }
                                        panel_dirty = true;
                                    }
                                    VK_ESCAPE => {
                                        panel_state.cancel_size_edit();
                                        panel_dirty = true;
                                    }
                                    _ => {}
                                }
                            } else if vk == VK_ESCAPE {
                                if panel_state.radial_species.is_some() {
                                    panel_state.radial_species = None;
                                    panel_state.hover = PanelTarget::None;
                                    panel_dirty = true;
                                } else if panel_state.lang_menu_open {
                                    panel_state.lang_menu_open = false;
                                    panel_dirty = true;
                                } else {
                                    push_event(InputEvent::PanelClose);
                                }
                            }
                        }
                    }
                    InputEvent::Quit => running = false,
                }
            }

            if !running {
                break;
            }

            if panel_open && panel_dirty {
                render_panel(&mut panel_pixmap, &panel_state, panel_dpi);
                panel_surface.present(panel_hwnd, &panel_pixmap, panel_pos.0, panel_pos.1);
                panel_dirty = false;
            }

            if appearance_changed {
                dot_pixmap = pet.active().render_cursor_dot(DOT_SIZE);
                dot_surface.present(
                    dot_hwnd,
                    &dot_pixmap,
                    last_dot_pos.0 - (DOT_SIZE as i32) / 2,
                    last_dot_pos.1 - (DOT_SIZE as i32) / 2,
                );
            }

            if let Some((x, y)) = latest_move {
                if (x, y) != last_dot_pos {
                    last_dot_pos = (x, y);
                    if !pet.active().paused() && pet.active().show_dot() {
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
            }

            if !pet.active().paused() && last_cursor_poll.elapsed() >= Duration::from_millis(140) {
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
                pet.active_mut().set_system_loading(manual_loading || sys_busy);
            }

            let now = Instant::now();
            let dt = (now - last_tick).as_secs_f32();
            last_tick = now;

            if !pet.active().paused() {
                let want_canvas = desired_canvas_size(pet.active().scale());
                if want_canvas != canvas_size {
                    canvas_size = want_canvas;
                    surface = LayeredSurface::new(canvas_size, canvas_size);
                    pixmap = Pixmap::new(canvas_size, canvas_size)
                        .expect("Failed to resize companion pixmap");
                }
                pet.active_mut().update(dt);
                if let Some(cue) = pet.active_mut().take_sound_cue() {
                    sound_bank.play(cue);
                }
                pet.active().render(&mut pixmap);
                let cpos = pet.active().pos();
                surface.present(
                    hwnd,
                    &pixmap,
                    cpos.x.round() as i32 - (canvas_size as i32) / 2,
                    cpos.y.round() as i32 - (canvas_size as i32 * 64) / 100,
                );
            }

            let is_sleeping = pet.active().is_sleeping();
            let is_paused = pet.active().paused();
            hi_timer.set_active(!is_paused && !is_sleeping);

            if is_paused {
                let has_pending = EVENTS
                    .get()
                    .and_then(|m| m.lock().ok())
                    .map(|q| !q.is_empty())
                    .unwrap_or(false);
                if !has_pending {
                    let _ = MsgWaitForMultipleObjectsEx(
                        None,
                        INFINITE,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }
            } else {
                let frame_budget = if is_sleeping && !panel_open {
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
                    if is_sleeping || panel_open {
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
        let _ = UnregisterHotKey(hwnd, HOTKEY_TOGGLE_PANEL);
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
