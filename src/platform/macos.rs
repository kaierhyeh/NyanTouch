//! Native macOS desktop companion backend using Apple system frameworks directly via FFI
//! (`AppKit`, `Foundation`, `CoreGraphics`, `CoreFoundation`, `CoreAudio`, `Carbon`) — zero extra crates!
//!
//! Features 100% parity with Windows:
//! - Transparent click-through floating companion & sticker cursor dot (`NSWindow` + `CALayer` GPU upload)
//! - Crisp Retina Menu Bar icon (`NSStatusBar`: Left-click = Settings Panel, Right-click = Pause/Resume)
//! - Global `F9` hotkey via `Carbon` `RegisterEventHotKey` (zero keyboard hooks!)
//! - Read-only `CGEventTap` global mouse/click/drag/scroll tracking with zero-permission `NSEvent.mouseLocation` fallback
//! - Native CoreAudio volume change listener (`AudioObjectAddPropertyListener`)
//! - Native `NSSound` procedural audio + auto-saved `~/Library/Application Support/NyanTouch/settings.ini`

use std::ffi::{c_char, c_void, CStr};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;

use crate::math::Vec2;
use crate::render::{default_slot_rgb, render_paw_icon};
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

fn desired_canvas_size(scale: f32) -> u32 {
    let raw = (256.0 * scale.max(1.0)).ceil() as u32;
    let clamped = raw.clamp(CANVAS_SIZE, 2240);
    (clamped + 63) & !63
}

type Id = *mut c_void;
type Sel = *mut c_void;
type Class = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct NSPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct NSSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct NSRect {
    origin: NSPoint,
    size: NSSize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AudioObjectPropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Class;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_allocateClassPair(superclass: Class, name: *const c_char, extra_bytes: usize) -> Class;
    fn objc_registerClassPair(cls: Class);
    fn class_addMethod(cls: Class, sel: Sel, imp: *const c_void, types: *const c_char) -> bool;
    fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {}

#[link(name = "Foundation", kind = "framework")]
extern "C" {}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFRunLoopCommonModes: *const c_void;
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopAddSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFMachPortCreateRunLoopSource(
        alloc: *const c_void,
        port: *mut c_void,
        order: isize,
    ) -> *mut c_void;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGDataProviderCreateWithData(
        info: *mut c_void,
        data: *const c_void,
        size: usize,
        release_data: Option<extern "C" fn(*mut c_void, *const c_void, usize)>,
    ) -> *mut c_void;
    fn CGDataProviderRelease(provider: *mut c_void);
    fn CGImageCreate(
        width: usize,
        height: usize,
        bits_per_component: usize,
        bits_per_pixel: usize,
        bytes_per_row: usize,
        space: *mut c_void,
        bitmap_info: u32,
        provider: *mut c_void,
        decode: *const f64,
        should_interpolate: bool,
        intent: i32,
    ) -> *mut c_void;
    fn CGImageRelease(image: *mut c_void);

    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: extern "C" fn(*mut c_void, u32, *mut c_void, *mut c_void) -> *mut c_void,
        user_info: *mut c_void,
    ) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
    fn CGEventGetLocation(event: *mut c_void) -> NSPoint;
    fn CGEventGetIntegerValueField(event: *mut c_void, field: u32) -> i64;
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32,
        num_types: u32,
        list: *const EventTypeSpec,
        user_data: *mut c_void,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        in_hot_key_code: u32,
        in_hot_key_modifiers: u32,
        in_hot_key_id: EventHotKeyID,
        in_target: *mut c_void,
        in_options: u32,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(in_hot_key: *mut c_void) -> i32;
}

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyData(
        in_object_id: u32,
        in_address: *const AudioObjectPropertyAddress,
        in_qualifier_data_size: u32,
        in_qualifier_data: *const c_void,
        io_data_size: *mut u32,
        out_data: *mut c_void,
    ) -> i32;
    fn AudioObjectAddPropertyListener(
        in_object_id: u32,
        in_address: *const AudioObjectPropertyAddress,
        in_listener: extern "C" fn(u32, u32, *const AudioObjectPropertyAddress, *mut c_void) -> i32,
        in_client_data: *mut c_void,
    ) -> i32;
}

// ============================================================================
// ABI-Safe Objective-C Message Helpers (100% safe on Apple Silicon & Intel x64)
// ============================================================================

#[inline]
unsafe fn cls(name: &[u8]) -> Class {
    objc_getClass(name.as_ptr() as *const c_char)
}

#[inline]
unsafe fn sel(name: &[u8]) -> Sel {
    sel_registerName(name.as_ptr() as *const c_char)
}

#[inline]
unsafe fn msg0(obj: Id, s: Sel) -> Id {
    let f: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s)
}

#[inline]
unsafe fn msg0_void(obj: Id, s: Sel) {
    let f: extern "C" fn(Id, Sel) = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s);
}

#[inline]
unsafe fn msg0_f64(obj: Id, s: Sel) -> f64 {
    let f: extern "C" fn(Id, Sel) -> f64 = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s)
}

#[inline]
unsafe fn msg0_u64(obj: Id, s: Sel) -> u64 {
    let f: extern "C" fn(Id, Sel) -> u64 = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s)
}

#[inline]
unsafe fn msg0_u16(obj: Id, s: Sel) -> u16 {
    let f: extern "C" fn(Id, Sel) -> u16 = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s)
}

#[inline]
unsafe fn msg0_point(obj: Id, s: Sel) -> NSPoint {
    let f: extern "C" fn(Id, Sel) -> NSPoint = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s)
}

#[inline]
unsafe fn msg0_rect(obj: Id, s: Sel) -> NSRect {
    #[cfg(target_arch = "x86_64")]
    {
        let mut out = NSRect::default();
        let f: extern "C" fn(*mut NSRect, Id, Sel) =
            std::mem::transmute(objc_msgSend_stret as *const ());
        f(&mut out, obj, s);
        out
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let f: extern "C" fn(Id, Sel) -> NSRect = std::mem::transmute(objc_msgSend as *const ());
        f(obj, s)
    }
}

#[inline]
unsafe fn msg1(obj: Id, s: Sel, a: Id) -> Id {
    let f: extern "C" fn(Id, Sel, Id) -> Id = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s, a)
}

#[inline]
unsafe fn msg1_void(obj: Id, s: Sel, a: Id) {
    let f: extern "C" fn(Id, Sel, Id) = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s, a);
}

#[inline]
unsafe fn msg1_bool(obj: Id, s: Sel, a: bool) {
    let f: extern "C" fn(Id, Sel, bool) = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s, a);
}

#[inline]
unsafe fn msg1_isize(obj: Id, s: Sel, a: isize) -> Id {
    let f: extern "C" fn(Id, Sel, isize) -> Id = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s, a)
}

#[inline]
unsafe fn msg1_usize(obj: Id, s: Sel, a: usize) -> Id {
    let f: extern "C" fn(Id, Sel, usize) -> Id = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s, a)
}

#[inline]
unsafe fn msg1_f64(obj: Id, s: Sel, a: f64) -> Id {
    let f: extern "C" fn(Id, Sel, f64) -> Id = std::mem::transmute(objc_msgSend as *const ());
    f(obj, s, a)
}

#[inline]
unsafe fn msg_nsstring(s: &str) -> Id {
    let c = cls(b"NSString\0");
    let raw = msg0(c, sel(b"alloc\0"));
    let f: extern "C" fn(Id, Sel, *const c_void, usize, usize) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    // NSUTF8StringEncoding = 4
    let obj = f(
        raw,
        sel(b"initWithBytes:length:encoding:\0"),
        s.as_ptr() as *const c_void,
        s.len(),
        4,
    );
    msg0(obj, sel(b"autorelease\0"))
}

// ============================================================================
// Constants & Shared Events
// ============================================================================

const CANVAS_SIZE: u32 = 320;
const DOT_SIZE: u32 = 24;
const VK_F9_MAC: u32 = 101; // Carbon kVK_F9 (0x65)
const KEY_ESCAPE_MAC: u16 = 53;

#[derive(Clone, Copy, Debug)]
enum InputEvent {
    Move(f32, f32),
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
    PanelKey(u16),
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

// ============================================================================
// CGImage Upload & NSWindow Helpers
// ============================================================================

extern "C" fn release_pixmap_box(info: *mut c_void, _data: *const c_void, _size: usize) {
    if !info.is_null() {
        unsafe {
            let _ = Box::from_raw(info as *mut Vec<u8>);
        }
    }
}

unsafe fn pixmap_to_cgimage(pm: &Pixmap) -> *mut c_void {
    let w = pm.width() as usize;
    let h = pm.height() as usize;
    let bytes = Box::new(pm.data().to_vec());
    let len = bytes.len();
    let data_ptr = bytes.as_ptr() as *const c_void;
    let info_ptr = Box::into_raw(bytes) as *mut c_void;

    let provider = CGDataProviderCreateWithData(info_ptr, data_ptr, len, Some(release_pixmap_box));
    if provider.is_null() {
        let _ = Box::from_raw(info_ptr as *mut Vec<u8>);
        return null_mut();
    }
    let space = CGColorSpaceCreateDeviceRGB();
    // kCGImageAlphaPremultipliedLast (1) | kCGBitmapByteOrder32Big (4 << 12) -> tiny-skia RGBA8 premul!
    let img = CGImageCreate(w, h, 8, 32, w * 4, space, 1 | (4 << 12), provider, null(), true, 0);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(provider);
    img
}

unsafe fn upload_pixmap_to_window(win: Id, pm: &Pixmap) {
    let view = msg0(win, sel(b"contentView\0"));
    if view.is_null() {
        return;
    }
    let layer = msg0(view, sel(b"layer\0"));
    if layer.is_null() {
        return;
    }
    let cg = pixmap_to_cgimage(pm);
    if !cg.is_null() {
        msg1_void(layer, sel(b"setContents:\0"), cg);
        CGImageRelease(cg);
    }
}

unsafe fn primary_screen_frame() -> NSRect {
    let screens = msg0(cls(b"NSScreen\0"), sel(b"screens\0"));
    if !screens.is_null() && msg0_u64(screens, sel(b"count\0")) > 0 {
        let first = msg1_usize(screens, sel(b"objectAtIndex:\0"), 0);
        if !first.is_null() {
            return msg0_rect(first, sel(b"frame\0"));
        }
    }
    let main = msg0(cls(b"NSScreen\0"), sel(b"mainScreen\0"));
    if !main.is_null() {
        return msg0_rect(main, sel(b"frame\0"));
    }
    NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize {
            width: 1440.0,
            height: 900.0,
        },
    }
}

unsafe fn screen_scale_for_window(win: Id) -> f32 {
    let sc = msg0_f64(win, sel(b"backingScaleFactor\0"));
    if sc >= 1.0 && sc <= 3.0 {
        sc as f32
    } else {
        2.0
    }
}

unsafe fn set_window_top_left(win: Id, x: f64, y: f64, w: f64, h: f64) {
    let prim_h = primary_screen_frame().size.height;
    let frame = NSRect {
        origin: NSPoint {
            x,
            y: prim_h - y - h,
        },
        size: NSSize {
            width: w,
            height: h,
        },
    };
    let f: extern "C" fn(Id, Sel, NSRect, bool) = std::mem::transmute(objc_msgSend as *const ());
    f(win, sel(b"setFrame:display:\0"), frame, false);
}

unsafe fn create_borderless_window(w: f64, h: f64, click_through: bool, level: isize) -> Id {
    let win_alloc = msg0(cls(b"NSWindow\0"), sel(b"alloc\0"));
    let rect = NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize {
            width: w,
            height: h,
        },
    };
    let f_init: extern "C" fn(Id, Sel, NSRect, usize, usize, bool) -> Id =
        std::mem::transmute(objc_msgSend as *const ());
    // styleMask = 0 (NSWindowStyleMaskBorderless), backing = 2 (NSBackingStoreBuffered)
    let win = f_init(
        win_alloc,
        sel(b"initWithContentRect:styleMask:backing:defer:\0"),
        rect,
        0,
        2,
        false,
    );
    msg1_bool(win, sel(b"setOpaque:\0"), false);
    let clear = msg0(cls(b"NSColor\0"), sel(b"clearColor\0"));
    msg1_void(win, sel(b"setBackgroundColor:\0"), clear);
    msg1_bool(win, sel(b"setHasShadow:\0"), false);
    msg1_bool(win, sel(b"setIgnoresMouseEvents:\0"), click_through);
    let _ = msg1_isize(win, sel(b"setLevel:\0"), level);
    // CanJoinAllSpaces (1<<0) | Stationary (1<<4) | IgnoresCycle (1<<6) | FullScreenAuxiliary (1<<8)
    let _ = msg1_usize(
        win,
        sel(b"setCollectionBehavior:\0"),
        (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8),
    );
    let view = msg0(win, sel(b"contentView\0"));
    msg1_bool(view, sel(b"setWantsLayer:\0"), true);
    win
}

unsafe fn detect_default_lang() -> Lang {
    let langs = msg0(cls(b"NSLocale\0"), sel(b"preferredLanguages\0"));
    if !langs.is_null() && msg0_u64(langs, sel(b"count\0")) > 0 {
        let first = msg1_usize(langs, sel(b"objectAtIndex:\0"), 0);
        if !first.is_null() {
            let f_utf8: extern "C" fn(Id, Sel) -> *const c_char =
                std::mem::transmute(objc_msgSend as *const ());
            let ptr = f_utf8(first, sel(b"UTF8String\0"));
            if !ptr.is_null() {
                if let Ok(s) = CStr::from_ptr(ptr).to_str() {
                    let low = s.to_ascii_lowercase();
                    if low.starts_with("zh-hant")
                        || low.starts_with("zh-tw")
                        || low.starts_with("zh-hk")
                    {
                        return Lang::ZhTw;
                    }
                    if low.starts_with("ja") {
                        return Lang::Ja;
                    }
                }
            }
        }
    }
    Lang::En
}

fn tray_tip_for(lang: Lang) -> &'static str {
    match lang {
        Lang::ZhTw => "にゃんタッチ (左鍵 / F9 設定面板 · 右鍵暫停與繼續)",
        Lang::En => "にゃんタッチ NyanTouch (Left / F9: Settings · Right: Pause)",
        Lang::Ja => "にゃんタッチ (左クリック / F9: 設定 · 右クリック: 一時停止)",
    }
}

// ============================================================================
// Global Event Tap (Read-Only), Carbon F9 Hotkey, CoreAudio Volume Listener
// ============================================================================

extern "C" fn event_tap_callback(
    _proxy: *mut c_void,
    ev_type: u32,
    event: *mut c_void,
    _user_info: *mut c_void,
) -> *mut c_void {
    unsafe {
        match ev_type {
            5 | 6 | 7 => {
                // MouseMoved, LeftMouseDragged, RightMouseDragged (CGEventGetLocation is already top-left!)
                let pt = CGEventGetLocation(event);
                push_event(InputEvent::Move(pt.x as f32, pt.y as f32));
            }
            1 => push_event(InputEvent::LeftDown),
            2 => push_event(InputEvent::LeftUp),
            3 => push_event(InputEvent::Click(PawSide::Right)),
            25 => push_event(InputEvent::Click(PawSide::Both)),
            22 => {
                // kCGScrollWheelEventDeltaAxis1 = 11
                let delta = CGEventGetIntegerValueField(event, 11) as i32;
                if delta != 0 {
                    push_event(InputEvent::Wheel(delta * 40));
                }
            }
            _ => {}
        }
    }
    event
}

unsafe fn install_global_mouse_tap() -> *mut c_void {
    let mask: u64 = (1u64 << 1)
        | (1u64 << 2)
        | (1u64 << 3)
        | (1u64 << 5)
        | (1u64 << 6)
        | (1u64 << 7)
        | (1u64 << 22)
        | (1u64 << 25);
    // kCGSessionEventTap = 1, kCGHeadInsertEventTap = 0, kCGEventTapOptionListenOnly = 1
    let tap = CGEventTapCreate(1, 0, 1, mask, event_tap_callback, null_mut());
    if !tap.is_null() {
        let src = CFMachPortCreateRunLoopSource(null(), tap, 0);
        if !src.is_null() {
            CFRunLoopAddSource(CFRunLoopGetMain(), src, kCFRunLoopCommonModes);
            CFRelease(src);
        }
        CGEventTapEnable(tap, true);
    }
    tap
}

extern "C" fn carbon_hotkey_handler(
    _next: *mut c_void,
    _event: *mut c_void,
    _user_data: *mut c_void,
) -> i32 {
    push_event(InputEvent::TogglePanel);
    0
}

unsafe fn install_f9_hotkey() -> *mut c_void {
    let target = GetApplicationEventTarget();
    let spec = EventTypeSpec {
        event_class: u32::from_be_bytes(*b"keyb"),
        event_kind: 5, // kEventHotKeyPressed
    };
    let _ = InstallEventHandler(
        target,
        carbon_hotkey_handler,
        1,
        &spec,
        null_mut(),
        null_mut(),
    );
    let hk_id = EventHotKeyID {
        signature: u32::from_be_bytes(*b"NYAN"),
        id: 1,
    };
    let mut hk_ref: *mut c_void = null_mut();
    let _ = RegisterEventHotKey(VK_F9_MAC, 0, hk_id, target, 0, &mut hk_ref);
    hk_ref
}

static LAST_MAC_VOL: OnceLock<Mutex<f32>> = OnceLock::new();

unsafe fn read_mac_output_volume(dev_id: u32) -> Option<f32> {
    for elem in [0u32, 1u32] {
        let addr = AudioObjectPropertyAddress {
            selector: u32::from_be_bytes(*b"volm"), // kAudioDevicePropertyVolumeScalar
            scope: u32::from_be_bytes(*b"outp"),    // kAudioDevicePropertyScopeOutput
            element: elem,
        };
        let mut vol = 0.0_f32;
        let mut sz = std::mem::size_of::<f32>() as u32;
        if AudioObjectGetPropertyData(
            dev_id,
            &addr,
            0,
            null(),
            &mut sz,
            &mut vol as *mut f32 as *mut c_void,
        ) == 0
        {
            return Some(vol);
        }
    }
    None
}

extern "C" fn coreaudio_volume_listener(
    obj_id: u32,
    _num_addrs: u32,
    _addrs: *const AudioObjectPropertyAddress,
    _client: *mut c_void,
) -> i32 {
    unsafe {
        if let Some(vol) = read_mac_output_volume(obj_id) {
            let mut loud = true;
            if let Some(m) = LAST_MAC_VOL.get() {
                if let Ok(mut prev) = m.lock() {
                    loud = vol >= *prev;
                    *prev = vol;
                }
            }
            push_event(InputEvent::VolumeKey(loud));
        }
    }
    0
}

unsafe fn install_volume_listener() {
    let addr = AudioObjectPropertyAddress {
        selector: u32::from_be_bytes(*b"dOut"), // kAudioHardwarePropertyDefaultOutputDevice
        scope: u32::from_be_bytes(*b"glob"),    // kAudioObjectPropertyScopeGlobal
        element: 0,
    };
    let mut dev_id: u32 = 0;
    let mut sz = std::mem::size_of::<u32>() as u32;
    if AudioObjectGetPropertyData(
        1, // kAudioObjectSystemObject
        &addr,
        0,
        null(),
        &mut sz,
        &mut dev_id as *mut u32 as *mut c_void,
    ) == 0
        && dev_id != 0
    {
        let init_vol = read_mac_output_volume(dev_id).unwrap_or(0.5);
        let _ = LAST_MAC_VOL.set(Mutex::new(init_vol));
        for elem in [0u32, 1u32] {
            let v_addr = AudioObjectPropertyAddress {
                selector: u32::from_be_bytes(*b"volm"),
                scope: u32::from_be_bytes(*b"outp"),
                element: elem,
            };
            let _ = AudioObjectAddPropertyListener(
                dev_id,
                &v_addr,
                coreaudio_volume_listener,
                null_mut(),
            );
        }
    }
}

// ============================================================================
// Custom Objective-C Classes (Status Item Target, Panel View & Delegate, 60Hz Timer)
// ============================================================================

extern "C" fn on_status_click(_this: Id, _cmd: Sel, _sender: Id) {
    unsafe {
        let app = msg0(cls(b"NSApplication\0"), sel(b"sharedApplication\0"));
        let ev = msg0(app, sel(b"currentEvent\0"));
        let mut is_right = false;
        if !ev.is_null() {
            let ev_type = msg0_u64(ev, sel(b"type\0"));
            let flags = msg0_u64(ev, sel(b"modifierFlags\0"));
            // NSEventTypeRightMouseUp = 4, NSEventModifierFlagOption = 1 << 19
            if ev_type == 4 || (flags & (1 << 19)) != 0 {
                is_right = true;
            }
        }
        if is_right {
            push_event(InputEvent::TogglePause);
        } else {
            push_event(InputEvent::TogglePanel);
        }
    }
}

extern "C" fn panel_accepts_first_responder(_this: Id, _cmd: Sel) -> bool {
    true
}

extern "C" fn panel_can_become_key(_this: Id, _cmd: Sel) -> bool {
    true
}

extern "C" fn panel_did_resign_key(_this: Id, _cmd: Sel, _notif: Id) {
    push_event(InputEvent::PanelClose);
}

unsafe fn panel_event_logical_xy(view: Id, event: Id) -> (f32, f32) {
    let win_pt = msg0_point(event, sel(b"locationInWindow\0"));
    let f_conv: extern "C" fn(Id, Sel, NSPoint, Id) -> NSPoint =
        std::mem::transmute(objc_msgSend as *const ());
    let local = f_conv(view, sel(b"convertPoint:fromView:\0"), win_pt, null_mut());
    // Convert view bottom-left coords -> top-left logical panel coords
    (local.x as f32, (PANEL_H as f64 - local.y) as f32)
}

extern "C" fn panel_mouse_moved(this: Id, _cmd: Sel, event: Id) {
    let (x, y) = unsafe { panel_event_logical_xy(this, event) };
    push_event(InputEvent::PanelHover(x, y));
}

extern "C" fn panel_mouse_down(this: Id, _cmd: Sel, event: Id) {
    let (x, y) = unsafe { panel_event_logical_xy(this, event) };
    push_event(InputEvent::PanelDown(x, y));
}

extern "C" fn panel_mouse_dragged(this: Id, _cmd: Sel, event: Id) {
    let (x, y) = unsafe { panel_event_logical_xy(this, event) };
    push_event(InputEvent::PanelHover(x, y));
}

extern "C" fn panel_mouse_up(_this: Id, _cmd: Sel, _event: Id) {
    push_event(InputEvent::PanelUp);
}

extern "C" fn panel_key_down(_this: Id, _cmd: Sel, event: Id) {
    let kc = unsafe { msg0_u16(event, sel(b"keyCode\0")) };
    push_event(InputEvent::PanelKey(kc));
}

// ============================================================================
// ActivePet & Main Runtime State
// ============================================================================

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

/// Authoritative one-way sync from live runtime state into `PanelState`
/// so the floating settings menu can never drift out of sync with the running companion.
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

struct MacAppState {
    app: Id,
    overlay_win: Id,
    dot_win: Id,
    panel_win: Id,
    status_button: Id,
    hotkey_ref: *mut c_void,
    has_event_tap: bool,

    pet: ActivePet,
    sound_bank: SoundBank,
    canvas_size: u32,
    pixmap: Pixmap,
    panel_pixmap: Pixmap,
    panel_dpi: f32,
    panel_state: PanelState,
    panel_open: bool,
    panel_pos: (f64, f64),
    panel_drag_offset: (f64, f64),
    panel_dirty: bool,
    last_panel_close: Instant,

    manual_loading: bool,
    last_cursor: Vec2,
    prev_buttons_mask: u64,
    last_tick: Instant,
    sleep_skip: u8,
}

static mut APP_STATE: *mut MacAppState = null_mut();

unsafe fn poll_cursor_top_left() -> Vec2 {
    let prim_h = primary_screen_frame().size.height;
    let pt = msg0_point(cls(b"NSEvent\0"), sel(b"mouseLocation\0"));
    Vec2::new(pt.x as f32, (prim_h - pt.y) as f32)
}

unsafe fn compute_mac_panel_pos(anchor: Vec2) -> (f64, f64) {
    let scr = primary_screen_frame();
    let pw = PANEL_W as f64;
    let ph = PANEL_H as f64;
    let x = (anchor.x as f64 - pw * 0.5).clamp(8.0, (scr.size.width - pw - 8.0).max(8.0));
    let y = if (anchor.y as f64) < scr.size.height * 0.5 {
        (anchor.y as f64 + 12.0).clamp(32.0, (scr.size.height - ph - 12.0).max(32.0))
    } else {
        (anchor.y as f64 - ph - 12.0).clamp(32.0, (scr.size.height - ph - 12.0).max(32.0))
    };
    (x, y)
}

extern "C" fn on_frame_tick(_this: Id, _cmd: Sel, _timer: Id) {
    unsafe {
        let pool = msg0(msg0(cls(b"NSAutoreleasePool\0"), sel(b"alloc\0")), sel(b"init\0"));
        if !APP_STATE.is_null() {
            tick_state(&mut *APP_STATE);
        }
        msg0_void(pool, sel(b"drain\0"));
    }
}

unsafe fn tick_state(st: &mut MacAppState) {
    // 1. Always poll cursor location (works even before macOS Accessibility permission is granted!)
    let polled_cur = poll_cursor_top_left();
    if !st.pet.active().paused() && polled_cur.sub(st.last_cursor).len() > 0.4 {
        push_event(InputEvent::Move(polled_cur.x, polled_cur.y));
    }
    // Zero-permission fallback for mouse button transitions when CGEventTap isn't active
    if !st.has_event_tap {
        let mask = msg0_u64(cls(b"NSEvent\0"), sel(b"pressedMouseButtons\0"));
        let prev = st.prev_buttons_mask;
        if (mask & 1) != 0 && (prev & 1) == 0 {
            push_event(InputEvent::LeftDown);
        } else if (mask & 1) == 0 && (prev & 1) != 0 {
            push_event(InputEvent::LeftUp);
        }
        if (mask & 2) != 0 && (prev & 2) == 0 {
            push_event(InputEvent::Click(PawSide::Right));
        }
        if (mask & 4) != 0 && (prev & 4) == 0 {
            push_event(InputEvent::Click(PawSide::Both));
        }
        st.prev_buttons_mask = mask;
    }

    // 2. Drain queued input & panel events
    let mut drained = Vec::new();
    if let Some(m) = EVENTS.get() {
        if let Ok(mut q) = m.lock() {
            std::mem::swap(&mut *q, &mut drained);
        }
    }

    let cursor_in_panel = |pt: Vec2, open: bool, ppos: (f64, f64)| -> bool {
        open && (pt.x as f64) >= ppos.0
            && (pt.x as f64) <= ppos.0 + PANEL_W as f64
            && (pt.y as f64) >= ppos.1
            && (pt.y as f64) <= ppos.1 + PANEL_H as f64
    };

    let mut appearance_changed = false;
    let mut moved_dot = false;

    for ev in drained {
        match ev {
            InputEvent::Move(x, y) => {
                let v = Vec2::new(x, y);
                st.last_cursor = v;
                moved_dot = true;
                if !st.pet.active().paused() && st.panel_state.drag == DragMode::None {
                    st.pet.active_mut().on_mouse_move(v);
                }
            }
            InputEvent::LeftDown => {
                if !st.pet.active().paused()
                    && st.panel_state.drag == DragMode::None
                    && !cursor_in_panel(st.last_cursor, st.panel_open, st.panel_pos)
                {
                    st.pet.active_mut().on_left_down();
                }
            }
            InputEvent::LeftUp => st.pet.active_mut().on_left_up(),
            InputEvent::Click(side) => {
                if !st.pet.active().paused()
                    && !cursor_in_panel(st.last_cursor, st.panel_open, st.panel_pos)
                {
                    st.pet.active_mut().on_click(side);
                }
            }
            InputEvent::Wheel(delta) => {
                if !st.pet.active().paused()
                    && !cursor_in_panel(st.last_cursor, st.panel_open, st.panel_pos)
                {
                    st.pet.active_mut().on_wheel(delta);
                }
            }
            InputEvent::VolumeKey(loud) => {
                if !st.pet.active().paused() {
                    st.pet.active_mut().on_volume_key(loud);
                }
            }
            InputEvent::TogglePause => {
                let next_paused = !st.pet.active().paused();
                st.pet.active_mut().set_paused(next_paused);
                sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                st.panel_dirty = true;
                if next_paused {
                    st.sound_bank.stop();
                    msg1_void(st.overlay_win, sel(b"orderOut:\0"), null_mut());
                    msg1_void(st.dot_win, sel(b"orderOut:\0"), null_mut());
                } else {
                    st.last_tick = Instant::now();
                    msg0_void(st.overlay_win, sel(b"orderFrontRegardless\0"));
                    if st.pet.active().show_dot() {
                        msg0_void(st.dot_win, sel(b"orderFrontRegardless\0"));
                    }
                }
            }
            InputEvent::TogglePanel => {
                if st.panel_open {
                    st.panel_open = false;
                    st.panel_state.lang_menu_open = false;
                    st.panel_state.radial_species = None;
                    if let Some(new_scale) = st.panel_state.commit_size_edit() {
                        st.pet.active_mut().set_scale(new_scale);
                        sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                        save_panel_settings(&st.panel_state);
                    }
                    st.panel_state.drag = DragMode::None;
                    st.panel_state.hover = PanelTarget::None;
                    st.last_panel_close = Instant::now();
                    msg1_void(st.panel_win, sel(b"orderOut:\0"), null_mut());
                } else if st.last_panel_close.elapsed() > Duration::from_millis(200) {
                    st.panel_pos = compute_mac_panel_pos(st.last_cursor);
                    set_window_top_left(
                        st.panel_win,
                        st.panel_pos.0,
                        st.panel_pos.1,
                        PANEL_W as f64,
                        PANEL_H as f64,
                    );
                    let new_dpi = screen_scale_for_window(st.panel_win);
                    let pw = ((PANEL_W as f32) * new_dpi).round() as u32;
                    let ph = ((PANEL_H as f32) * new_dpi).round() as u32;
                    if pw != st.panel_pixmap.width() || ph != st.panel_pixmap.height() {
                        st.panel_dpi = new_dpi;
                        st.panel_pixmap = Pixmap::new(pw, ph).unwrap();
                    }
                    st.panel_state.lang_menu_open = false;
                    st.panel_state.radial_species = None;
                    st.panel_state.cancel_size_edit();
                    st.panel_state.hover = PanelTarget::None;
                    st.panel_state.drag = DragMode::None;
                    sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                    st.panel_state.sync_hsv_from_active();
                    st.panel_open = true;
                    render_panel(&mut st.panel_pixmap, &st.panel_state, st.panel_dpi);
                    upload_pixmap_to_window(st.panel_win, &st.panel_pixmap);
                    msg1_bool(st.app, sel(b"activateIgnoringOtherApps:\0"), true);
                    msg1_void(st.panel_win, sel(b"makeKeyAndOrderFront:\0"), null_mut());
                    st.panel_dirty = false;
                }
            }
            InputEvent::PanelClose => {
                if st.panel_open {
                    st.panel_open = false;
                    st.panel_state.lang_menu_open = false;
                    st.panel_state.radial_species = None;
                    if let Some(new_scale) = st.panel_state.commit_size_edit() {
                        st.pet.active_mut().set_scale(new_scale);
                        sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                        save_panel_settings(&st.panel_state);
                    }
                    st.panel_state.drag = DragMode::None;
                    st.panel_state.hover = PanelTarget::None;
                    st.last_panel_close = Instant::now();
                    msg1_void(st.panel_win, sel(b"orderOut:\0"), null_mut());
                }
            }
            InputEvent::PanelHover(lx, ly) => {
                if st.panel_open {
                    match st.panel_state.drag {
                        DragMode::MovePanel => {
                            let cur = poll_cursor_top_left();
                            let nx = cur.x as f64 - st.panel_drag_offset.0;
                            let ny = cur.y as f64 - st.panel_drag_offset.1;
                            st.panel_pos = (nx, ny);
                            set_window_top_left(
                                st.panel_win,
                                nx,
                                ny,
                                PANEL_W as f64,
                                PANEL_H as f64,
                            );
                        }
                        DragMode::Size => {
                            let new_scale = slider_scale_from_x(lx);
                            if (new_scale - st.pet.active().scale()).abs() > 0.002 {
                                st.pet.active_mut().set_scale(new_scale);
                                st.panel_state.scale = new_scale;
                                st.panel_dirty = true;
                            }
                        }
                        DragMode::Hue | DragMode::Sat | DragMode::Val => {
                            match st.panel_state.drag {
                                DragMode::Hue => st.panel_state.hsv.0 = hsv_t_from_x(lx) * 360.0,
                                DragMode::Sat => st.panel_state.hsv.1 = hsv_t_from_x(lx),
                                _ => st.panel_state.hsv.2 = hsv_t_from_x(lx),
                            }
                            let rgb = hsv_to_rgb(
                                st.panel_state.hsv.0,
                                st.panel_state.hsv.1,
                                st.panel_state.hsv.2,
                            );
                            st.pet
                                .cat
                                .appearance
                                .colors
                                .set(st.panel_state.active_slot, Some(rgb));
                            st.panel_state.appearance = st.pet.cat.appearance;
                            if st.pet.active().kind() != SpeciesKind::Cat {
                                st.pet
                                    .switch_to(SpeciesKind::Cat, st.last_cursor, st.manual_loading);
                                st.panel_state.species = SpeciesKind::Cat;
                            }
                            appearance_changed = true;
                            st.panel_dirty = true;
                        }
                        DragMode::None | DragMode::Radial => {
                            let h = hit_test(
                                lx,
                                ly,
                                st.panel_state.tab,
                                st.panel_state.species,
                                st.panel_state.lang_menu_open,
                                st.panel_state.radial_species,
                            );
                            if h != st.panel_state.hover {
                                st.panel_state.hover = h;
                                st.panel_dirty = true;
                            }
                        }
                    }
                }
            }
            InputEvent::PanelDown(lx, ly) => {
                if st.panel_open {
                    let target = hit_test(
                        lx,
                        ly,
                        st.panel_state.tab,
                        st.panel_state.species,
                        st.panel_state.lang_menu_open,
                        st.panel_state.radial_species,
                    );
                    st.panel_state.hover = target;
                    if st.panel_state.editing_size && target != PanelTarget::SizeInput {
                        if let Some(new_scale) = st.panel_state.commit_size_edit() {
                            st.pet.active_mut().set_scale(new_scale);
                            save_panel_settings(&st.panel_state);
                        }
                        st.panel_dirty = true;
                    }
                    let cur = st.last_cursor;
                    match target {
                        PanelTarget::HeaderDrag => {
                            let c = poll_cursor_top_left();
                            st.panel_drag_offset = (c.x as f64 - st.panel_pos.0, c.y as f64 - st.panel_pos.1);
                            st.panel_state.drag = DragMode::MovePanel;
                            st.panel_dirty = true;
                        }
                        PanelTarget::LangBtn => {
                            st.panel_state.lang_menu_open = !st.panel_state.lang_menu_open;
                            st.panel_dirty = true;
                        }
                        PanelTarget::LangOption(lang) => {
                            st.panel_state.lang = lang;
                            st.panel_state.lang_menu_open = false;
                            if !st.status_button.is_null() {
                                let tip = msg_nsstring(tray_tip_for(lang));
                                msg1_void(st.status_button, sel(b"setToolTip:\0"), tip);
                            }
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::Tab(t) => {
                            st.panel_state.tab = t;
                            st.panel_state.sync_hsv_from_active();
                            st.panel_dirty = true;
                        }
                        PanelTarget::OutsideCard => {
                            push_event(InputEvent::PanelClose);
                        }
                        PanelTarget::RadialHub | PanelTarget::RadialDismiss => {
                            st.panel_state.radial_species = None;
                            st.panel_state.hover = PanelTarget::None;
                            st.panel_dirty = true;
                        }
                        PanelTarget::Species(sp) => {
                            st.pet.switch_to(sp, cur, st.manual_loading);
                            sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                            if species_style_count(sp) > 1 {
                                st.panel_state.radial_species = Some(sp);
                                st.panel_state.drag = DragMode::Radial;
                                st.panel_state.hover = PanelTarget::RadialHub;
                            } else {
                                st.panel_state.radial_species = None;
                            }
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::Coat(c) => {
                            if st.pet.cat.coat != c {
                                st.pet.cat.appearance.colors.fur = None;
                                st.pet.cat.appearance.colors.stripe = None;
                                st.pet.cat.appearance.colors.bib = None;
                            }
                            st.pet.cat.coat = c;
                            st.pet.switch_to(SpeciesKind::Cat, cur, st.manual_loading);
                            st.panel_state.radial_species = None;
                            sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                            st.panel_state.sync_hsv_from_active();
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::SharkVariantBtn(sv) => {
                            st.pet.set_shark_variant(sv);
                            st.pet.switch_to(SpeciesKind::Shark, cur, st.manual_loading);
                            st.panel_state.radial_species = None;
                            sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::SparrowVariantBtn(bv) => {
                            st.pet.set_sparrow_variant(bv);
                            st.pet.switch_to(SpeciesKind::Sparrow, cur, st.manual_loading);
                            st.panel_state.radial_species = None;
                            sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::SizeInput => {
                            st.panel_state.start_size_edit();
                            st.panel_dirty = true;
                        }
                        PanelTarget::SizeReset => {
                            if (st.pet.active().scale() - SCALE_LARGE).abs() >= 0.025 {
                                st.panel_state.cancel_size_edit();
                                st.pet.active_mut().set_scale(SCALE_LARGE);
                                sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                                save_panel_settings(&st.panel_state);
                                st.panel_dirty = true;
                            }
                        }
                        PanelTarget::SizeSlider => {
                            st.panel_state.drag = DragMode::Size;
                            let new_scale = slider_scale_from_x(lx);
                            st.pet.active_mut().set_scale(new_scale);
                            st.panel_state.scale = new_scale;
                            st.panel_dirty = true;
                        }
                        PanelTarget::DragStyleBtn(ds) => {
                            st.pet.cat.drag_style = ds;
                            st.panel_state.drag_style = ds;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::ToggleDot => {
                            let next_dot = !st.pet.active().show_dot();
                            st.pet.active_mut().set_show_dot(next_dot);
                            st.panel_state.show_dot = next_dot;
                            if next_dot && !st.pet.active().paused() {
                                msg0_void(st.dot_win, sel(b"orderFrontRegardless\0"));
                            } else {
                                msg1_void(st.dot_win, sel(b"orderOut:\0"), null_mut());
                            }
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::ToggleSound => {
                            st.sound_bank.enabled = !st.sound_bank.enabled;
                            st.panel_state.sound_enabled = st.sound_bank.enabled;
                            if st.sound_bank.enabled {
                                let preview_cue = match st.pet.active().kind() {
                                    SpeciesKind::Sparrow => SoundCue::Chirp,
                                    _ => SoundCue::Meow,
                                };
                                st.sound_bank.play(preview_cue);
                            } else {
                                st.sound_bank.stop();
                            }
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::ToggleLoad => {
                            st.manual_loading = !st.manual_loading;
                            st.panel_state.manual_load = st.manual_loading;
                            st.pet.active_mut().set_system_loading(st.manual_loading);
                            st.panel_dirty = true;
                        }
                        PanelTarget::ToggleBones => {
                            let next_bones = !st.pet.active().show_bones();
                            st.pet.active_mut().set_show_bones(next_bones);
                            st.panel_state.show_bones = next_bones;
                            st.panel_dirty = true;
                        }
                        PanelTarget::SyncEyesBtn => {
                            let src_rgb = match st.panel_state.active_slot {
                                ColorSlot::EyeR => st
                                    .pet
                                    .cat
                                    .appearance
                                    .colors
                                    .eye_r
                                    .unwrap_or_else(|| default_slot_rgb(st.pet.cat.coat, ColorSlot::EyeR)),
                                _ => st
                                    .pet
                                    .cat
                                    .appearance
                                    .colors
                                    .eye_l
                                    .or(st.pet.cat.appearance.colors.eye_r)
                                    .unwrap_or_else(|| default_slot_rgb(st.pet.cat.coat, ColorSlot::EyeL)),
                            };
                            st.pet.cat.appearance.colors.eye_l = Some(src_rgb);
                            st.pet.cat.appearance.colors.eye_r = Some(src_rgb);
                            st.pet.switch_to(SpeciesKind::Cat, cur, st.manual_loading);
                            st.panel_state.species = SpeciesKind::Cat;
                            st.panel_state.appearance = st.pet.cat.appearance;
                            st.panel_state.sync_hsv_from_active();
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::EyeShapeBtn(sh) => {
                            st.pet.cat.appearance.eye_style.shape = sh;
                            st.pet.switch_to(SpeciesKind::Cat, cur, st.manual_loading);
                            st.panel_state.species = SpeciesKind::Cat;
                            st.panel_state.appearance = st.pet.cat.appearance;
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::EyeFillBtn(fl) => {
                            st.pet.cat.appearance.eye_style.fill = fl;
                            st.pet.switch_to(SpeciesKind::Cat, cur, st.manual_loading);
                            st.panel_state.species = SpeciesKind::Cat;
                            st.panel_state.appearance = st.pet.cat.appearance;
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::ColorSlotBtn(slot) => {
                            st.panel_state.active_slot = slot;
                            st.panel_state.sync_hsv_from_active();
                            st.panel_dirty = true;
                        }
                        PanelTarget::Swatch(idx) => {
                            if let Some(&rgb) = QUICK_SWATCHES.get(idx) {
                                st.pet
                                    .cat
                                    .appearance
                                    .colors
                                    .set(st.panel_state.active_slot, Some(rgb));
                                st.pet.switch_to(SpeciesKind::Cat, cur, st.manual_loading);
                                st.panel_state.species = SpeciesKind::Cat;
                                st.panel_state.appearance = st.pet.cat.appearance;
                                st.panel_state.hsv = rgb_to_hsv(rgb);
                                appearance_changed = true;
                                save_panel_settings(&st.panel_state);
                                st.panel_dirty = true;
                            }
                        }
                        PanelTarget::HueSlider | PanelTarget::SatSlider | PanelTarget::ValSlider => {
                            st.panel_state.drag = match target {
                                PanelTarget::HueSlider => {
                                    st.panel_state.hsv.0 = hsv_t_from_x(lx) * 360.0;
                                    DragMode::Hue
                                }
                                PanelTarget::SatSlider => {
                                    st.panel_state.hsv.1 = hsv_t_from_x(lx);
                                    DragMode::Sat
                                }
                                _ => {
                                    st.panel_state.hsv.2 = hsv_t_from_x(lx);
                                    DragMode::Val
                                }
                            };
                            let rgb = hsv_to_rgb(
                                st.panel_state.hsv.0,
                                st.panel_state.hsv.1,
                                st.panel_state.hsv.2,
                            );
                            st.pet
                                .cat
                                .appearance
                                .colors
                                .set(st.panel_state.active_slot, Some(rgb));
                            st.pet.switch_to(SpeciesKind::Cat, cur, st.manual_loading);
                            st.panel_state.species = SpeciesKind::Cat;
                            st.panel_state.appearance = st.pet.cat.appearance;
                            appearance_changed = true;
                            st.panel_dirty = true;
                        }
                        PanelTarget::SavePresetBtn => {
                            st.pet.cat.appearance.save_current_as_preset();
                            st.panel_state.appearance = st.pet.cat.appearance;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::ApplyPresetBtn => {
                            if st.pet.cat.appearance.apply_saved_preset() {
                                st.pet.switch_to(SpeciesKind::Cat, cur, st.manual_loading);
                                st.panel_state.species = SpeciesKind::Cat;
                                st.panel_state.appearance = st.pet.cat.appearance;
                                st.panel_state.sync_hsv_from_active();
                                appearance_changed = true;
                                save_panel_settings(&st.panel_state);
                                st.panel_dirty = true;
                            }
                        }
                        PanelTarget::ResetColorsBtn => {
                            st.pet.cat.appearance.reset_colors();
                            st.pet.switch_to(SpeciesKind::Cat, cur, st.manual_loading);
                            sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                            st.panel_state.sync_hsv_from_active();
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                            st.panel_dirty = true;
                        }
                        PanelTarget::PauseBtn => push_event(InputEvent::TogglePause),
                        PanelTarget::ExitBtn => push_event(InputEvent::Quit),
                        PanelTarget::None => {
                            if st.panel_state.lang_menu_open {
                                st.panel_state.lang_menu_open = false;
                                st.panel_dirty = true;
                            }
                        }
                    }
                }
            }
            InputEvent::PanelUp => {
                if st.panel_state.drag == DragMode::Radial {
                    st.panel_state.drag = DragMode::None;
                    let cur = st.last_cursor;
                    match st.panel_state.hover {
                        PanelTarget::Coat(c) => {
                            if st.pet.cat.coat != c {
                                st.pet.cat.appearance.colors.fur = None;
                                st.pet.cat.appearance.colors.stripe = None;
                                st.pet.cat.appearance.colors.bib = None;
                            }
                            st.pet.cat.coat = c;
                            st.pet.switch_to(SpeciesKind::Cat, cur, st.manual_loading);
                            st.panel_state.radial_species = None;
                            sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                            st.panel_state.sync_hsv_from_active();
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                        }
                        PanelTarget::SharkVariantBtn(sv) => {
                            st.pet.set_shark_variant(sv);
                            st.pet.switch_to(SpeciesKind::Shark, cur, st.manual_loading);
                            st.panel_state.radial_species = None;
                            sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                        }
                        PanelTarget::SparrowVariantBtn(bv) => {
                            st.pet.set_sparrow_variant(bv);
                            st.pet.switch_to(SpeciesKind::Sparrow, cur, st.manual_loading);
                            st.panel_state.radial_species = None;
                            sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                            appearance_changed = true;
                            save_panel_settings(&st.panel_state);
                        }
                        PanelTarget::RadialDismiss => {
                            st.panel_state.radial_species = None;
                        }
                        _ => {}
                    }
                    st.panel_dirty = true;
                } else if st.panel_state.drag != DragMode::None {
                    let was_move = st.panel_state.drag == DragMode::MovePanel;
                    st.panel_state.drag = DragMode::None;
                    if !was_move {
                        sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                        save_panel_settings(&st.panel_state);
                    }
                    st.panel_dirty = true;
                }
            }
            InputEvent::PanelKey(kc) => {
                if st.panel_open {
                    if st.panel_state.editing_size {
                        // macOS virtual keycodes for 0-9 (top row & numpad), Backspace (51), Return (36/76), Escape (53)
                        let digit = match kc {
                            29 | 82 => Some(b'0'),
                            18 | 83 => Some(b'1'),
                            19 | 84 => Some(b'2'),
                            20 | 85 => Some(b'3'),
                            21 | 86 => Some(b'4'),
                            23 | 87 => Some(b'5'),
                            22 | 88 => Some(b'6'),
                            26 | 89 => Some(b'7'),
                            28 | 91 => Some(b'8'),
                            25 | 92 => Some(b'9'),
                            _ => None,
                        };
                        if let Some(d) = digit {
                            st.panel_state.push_size_digit(d);
                            st.panel_dirty = true;
                        } else if kc == 51 {
                            st.panel_state.pop_size_digit();
                            st.panel_dirty = true;
                        } else if kc == 36 || kc == 76 {
                            if let Some(new_scale) = st.panel_state.commit_size_edit() {
                                st.pet.active_mut().set_scale(new_scale);
                                sync_panel_state(&mut st.panel_state, &st.pet, st.sound_bank.enabled, st.manual_loading);
                                save_panel_settings(&st.panel_state);
                            }
                            st.panel_dirty = true;
                        } else if kc == KEY_ESCAPE_MAC {
                            st.panel_state.cancel_size_edit();
                            st.panel_dirty = true;
                        }
                    } else if kc == KEY_ESCAPE_MAC {
                        if st.panel_state.radial_species.is_some() {
                            st.panel_state.radial_species = None;
                            st.panel_state.hover = PanelTarget::None;
                            st.panel_dirty = true;
                        } else if st.panel_state.lang_menu_open {
                            st.panel_state.lang_menu_open = false;
                            st.panel_dirty = true;
                        } else {
                            push_event(InputEvent::PanelClose);
                        }
                    }
                }
            }
            InputEvent::Quit => {
                if !st.hotkey_ref.is_null() {
                    let _ = UnregisterEventHotKey(st.hotkey_ref);
                }
                msg1_void(st.app, sel(b"terminate:\0"), null_mut());
                return;
            }
        }
    }

    if st.panel_open && st.panel_dirty {
        render_panel(&mut st.panel_pixmap, &st.panel_state, st.panel_dpi);
        upload_pixmap_to_window(st.panel_win, &st.panel_pixmap);
        st.panel_dirty = false;
    }

    if appearance_changed {
        let dot_pm = st.pet.active().render_cursor_dot(DOT_SIZE);
        upload_pixmap_to_window(st.dot_win, &dot_pm);
    }

    if moved_dot && !st.pet.active().paused() && st.pet.active().show_dot() {
        set_window_top_left(
            st.dot_win,
            st.last_cursor.x as f64 - DOT_SIZE as f64 * 0.5,
            st.last_cursor.y as f64 - DOT_SIZE as f64 * 0.5,
            DOT_SIZE as f64,
            DOT_SIZE as f64,
        );
    }

    // 3. Advance physics & render companion (throttled ~20 FPS while sleeping to save MacBook battery!)
    let now = Instant::now();
    let dt = (now - st.last_tick).as_secs_f32();
    st.last_tick = now;

    if !st.pet.active().paused() {
        let is_sleeping = st.pet.active().is_sleeping();
        if is_sleeping && !st.panel_open {
            st.sleep_skip = (st.sleep_skip + 1) % 3;
            if st.sleep_skip != 0 {
                st.pet.active_mut().update(dt);
                return;
            }
        } else {
            st.sleep_skip = 0;
        }
        let want_canvas = desired_canvas_size(st.pet.active().scale());
        if want_canvas != st.canvas_size {
            st.canvas_size = want_canvas;
            st.pixmap = Pixmap::new(st.canvas_size, st.canvas_size).expect("resize pixmap");
        }
        st.pet.active_mut().update(dt);
        if let Some(cue) = st.pet.active_mut().take_sound_cue() {
            st.sound_bank.play(cue);
        }
        st.pet.active().render(&mut st.pixmap);
        upload_pixmap_to_window(st.overlay_win, &st.pixmap);
        let cpos = st.pet.active().pos();
        set_window_top_left(
            st.overlay_win,
            cpos.x as f64 - st.canvas_size as f64 * 0.5,
            cpos.y as f64 - (st.canvas_size as f64 * 0.64),
            st.canvas_size as f64,
            st.canvas_size as f64,
        );
    }
}

pub fn run() {
    let _ = EVENTS.set(Mutex::new(Vec::with_capacity(64)));

    unsafe {
        let init_pool = msg0(msg0(cls(b"NSAutoreleasePool\0"), sel(b"alloc\0")), sel(b"init\0"));
        let app = msg0(cls(b"NSApplication\0"), sel(b"sharedApplication\0"));
        // NSApplicationActivationPolicyAccessory (1) -> Menu Bar companion with NO Dock icon!
        let _ = msg1_isize(app, sel(b"setActivationPolicy:\0"), 1);

        let default_lang = detect_default_lang();
        let loaded_cfg = load_settings(default_lang);
        let current_lang = loaded_cfg.as_ref().map(|c| c.lang).unwrap_or(default_lang);

        let init_cursor = poll_cursor_top_left();
        let mut pet = ActivePet::new(init_cursor);
        let mut sound_enabled = false;
        let mut initial_species = SpeciesKind::Cat;
        if let Some(cfg) = loaded_cfg {
            pet.cat.coat = cfg.coat;
            pet.cat.drag_style = cfg.drag_style;
            pet.cat.scale = cfg.scale;
            pet.cat.show_dot = cfg.show_dot;
            pet.cat.appearance = cfg.appearance;
            pet.shark_variant = cfg.shark_variant;
            pet.sparrow_variant = cfg.sparrow_variant;
            sound_enabled = cfg.sound_enabled;
            initial_species = cfg.species;
        }
        if initial_species != SpeciesKind::Cat {
            pet.switch_to(initial_species, init_cursor, false);
        }
        let sound_bank = SoundBank::new(sound_enabled);

        // 1. Create borderless transparent click-through Companion & Dot windows (NSStatusWindowLevel = 25)
        let overlay_win = create_borderless_window(CANVAS_SIZE as f64, CANVAS_SIZE as f64, true, 25);
        let dot_win = create_borderless_window(DOT_SIZE as f64, DOT_SIZE as f64, true, 25);

        let dot_pm = pet.active().render_cursor_dot(DOT_SIZE);
        upload_pixmap_to_window(dot_win, &dot_pm);
        set_window_top_left(
            dot_win,
            init_cursor.x as f64 - DOT_SIZE as f64 * 0.5,
            init_cursor.y as f64 - DOT_SIZE as f64 * 0.5,
            DOT_SIZE as f64,
            DOT_SIZE as f64,
        );
        msg0_void(overlay_win, sel(b"orderFrontRegardless\0"));
        if pet.active().show_dot() {
            msg0_void(dot_win, sel(b"orderFrontRegardless\0"));
        }

        // 2. Register custom NSWindow/NSView/Delegate subclasses for interactive Settings Panel
        let panel_win_cls = objc_allocateClassPair(cls(b"NSWindow\0"), b"NyanPanelWindow\0".as_ptr() as *const c_char, 0);
        if !panel_win_cls.is_null() {
            let _ = class_addMethod(
                panel_win_cls,
                sel(b"canBecomeKeyWindow\0"),
                panel_can_become_key as *const c_void,
                b"B@:\0".as_ptr() as *const c_char,
            );
            objc_registerClassPair(panel_win_cls);
        }
        let panel_view_cls = objc_allocateClassPair(cls(b"NSView\0"), b"NyanPanelView\0".as_ptr() as *const c_char, 0);
        if !panel_view_cls.is_null() {
            let _ = class_addMethod(
                panel_view_cls,
                sel(b"acceptsFirstResponder\0"),
                panel_accepts_first_responder as *const c_void,
                b"B@:\0".as_ptr() as *const c_char,
            );
            let _ = class_addMethod(
                panel_view_cls,
                sel(b"mouseMoved:\0"),
                panel_mouse_moved as *const c_void,
                b"v@:@\0".as_ptr() as *const c_char,
            );
            let _ = class_addMethod(
                panel_view_cls,
                sel(b"mouseDown:\0"),
                panel_mouse_down as *const c_void,
                b"v@:@\0".as_ptr() as *const c_char,
            );
            let _ = class_addMethod(
                panel_view_cls,
                sel(b"mouseDragged:\0"),
                panel_mouse_dragged as *const c_void,
                b"v@:@\0".as_ptr() as *const c_char,
            );
            let _ = class_addMethod(
                panel_view_cls,
                sel(b"mouseUp:\0"),
                panel_mouse_up as *const c_void,
                b"v@:@\0".as_ptr() as *const c_char,
            );
            let _ = class_addMethod(
                panel_view_cls,
                sel(b"keyDown:\0"),
                panel_key_down as *const c_void,
                b"v@:@\0".as_ptr() as *const c_char,
            );
            objc_registerClassPair(panel_view_cls);
        }
        let panel_del_cls = objc_allocateClassPair(cls(b"NSObject\0"), b"NyanPanelDelegate\0".as_ptr() as *const c_char, 0);
        if !panel_del_cls.is_null() {
            let _ = class_addMethod(
                panel_del_cls,
                sel(b"windowDidResignKey:\0"),
                panel_did_resign_key as *const c_void,
                b"v@:@\0".as_ptr() as *const c_char,
            );
            objc_registerClassPair(panel_del_cls);
        }

        let p_rect = NSRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize {
                width: PANEL_W as f64,
                height: PANEL_H as f64,
            },
        };
        let p_win_alloc = msg0(cls(b"NyanPanelWindow\0"), sel(b"alloc\0"));
        let f_init_win: extern "C" fn(Id, Sel, NSRect, usize, usize, bool) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let panel_win = f_init_win(
            p_win_alloc,
            sel(b"initWithContentRect:styleMask:backing:defer:\0"),
            p_rect,
            0,
            2,
            false,
        );
        msg1_bool(panel_win, sel(b"setOpaque:\0"), false);
        msg1_void(panel_win, sel(b"setBackgroundColor:\0"), msg0(cls(b"NSColor\0"), sel(b"clearColor\0")));
        msg1_bool(panel_win, sel(b"setHasShadow:\0"), false);
        msg1_bool(panel_win, sel(b"setAcceptsMouseMovedEvents:\0"), true);
        let _ = msg1_isize(panel_win, sel(b"setLevel:\0"), 26);
        let _ = msg1_usize(panel_win, sel(b"setCollectionBehavior:\0"), (1 << 0) | (1 << 8));

        let p_view_alloc = msg0(cls(b"NyanPanelView\0"), sel(b"alloc\0"));
        let f_init_view: extern "C" fn(Id, Sel, NSRect) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let panel_view = f_init_view(p_view_alloc, sel(b"initWithFrame:\0"), p_rect);
        msg1_bool(panel_view, sel(b"setWantsLayer:\0"), true);
        // NSTrackingArea for smooth hover highlights!
        let ta_alloc = msg0(cls(b"NSTrackingArea\0"), sel(b"alloc\0"));
        let f_init_ta: extern "C" fn(Id, Sel, NSRect, usize, Id, Id) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        // NSTrackingMouseMoved (0x02) | NSTrackingActiveAlways (0x80) | NSTrackingInVisibleRect (0x200)
        let ta = f_init_ta(
            ta_alloc,
            sel(b"initWithRect:options:owner:userInfo:\0"),
            p_rect,
            0x02 | 0x80 | 0x200,
            panel_view,
            null_mut(),
        );
        msg1_void(panel_view, sel(b"addTrackingArea:\0"), ta);
        msg1_void(panel_win, sel(b"setContentView:\0"), panel_view);
        let panel_del = msg0(msg0(cls(b"NyanPanelDelegate\0"), sel(b"alloc\0")), sel(b"init\0"));
        msg1_void(panel_win, sel(b"setDelegate:\0"), panel_del);

        // 3. Create Menu Bar Status Item with crisp 2x Retina Vector Paw Icon
        let status_cls = objc_allocateClassPair(cls(b"NSObject\0"), b"NyanStatusTarget\0".as_ptr() as *const c_char, 0);
        if !status_cls.is_null() {
            let _ = class_addMethod(
                status_cls,
                sel(b"onStatusClick:\0"),
                on_status_click as *const c_void,
                b"v@:@\0".as_ptr() as *const c_char,
            );
            objc_registerClassPair(status_cls);
        }
        let status_target = msg0(msg0(cls(b"NyanStatusTarget\0"), sel(b"alloc\0")), sel(b"init\0"));
        let status_bar = msg0(cls(b"NSStatusBar\0"), sel(b"systemStatusBar\0"));
        // NSSquareStatusItemLength = -2.0
        let status_item = msg1_f64(status_bar, sel(b"statusItemWithLength:\0"), -2.0);
        let _ = msg0(status_item, sel(b"retain\0"));
        let status_button = msg0(status_item, sel(b"button\0"));
        if !status_button.is_null() {
            let paw_pm = render_paw_icon(36, false);
            let paw_cg = pixmap_to_cgimage(&paw_pm);
            if !paw_cg.is_null() {
                let img_alloc = msg0(cls(b"NSImage\0"), sel(b"alloc\0"));
                let f_img: extern "C" fn(Id, Sel, *mut c_void, NSSize) -> Id =
                    std::mem::transmute(objc_msgSend as *const ());
                let ns_img = f_img(
                    img_alloc,
                    sel(b"initWithCGImage:size:\0"),
                    paw_cg,
                    NSSize {
                        width: 18.0,
                        height: 18.0,
                    },
                );
                msg1_void(status_button, sel(b"setImage:\0"), ns_img);
                CGImageRelease(paw_cg);
            }
            msg1_void(status_button, sel(b"setToolTip:\0"), msg_nsstring(tray_tip_for(current_lang)));
            msg1_void(status_button, sel(b"setTarget:\0"), status_target);
            let f_act: extern "C" fn(Id, Sel, Sel) = std::mem::transmute(objc_msgSend as *const ());
            f_act(status_button, sel(b"setAction:\0"), sel(b"onStatusClick:\0"));
            // NSEventMaskLeftMouseUp (1 << 2) | NSEventMaskRightMouseUp (1 << 4)
            let _ = msg1_usize(status_button, sel(b"sendActionOn:\0"), (1 << 2) | (1 << 4));
        }

        // 4. Global Read-Only Mouse Event Tap + Carbon F9 Hotkey + CoreAudio Volume Listener
        let tap = install_global_mouse_tap();
        let hotkey_ref = install_f9_hotkey();
        install_volume_listener();

        // 5. Initialize State & 60Hz NSTimer loop
        let panel_dpi = screen_scale_for_window(panel_win);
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
            manual_load: false,
            show_bones: pet.active().show_bones(),
            hover: PanelTarget::None,
            drag: DragMode::None,
        };
        panel_state.sync_hsv_from_active();

        let init_canvas = desired_canvas_size(pet.active().scale());
        let state = Box::new(MacAppState {
            app,
            overlay_win,
            dot_win,
            panel_win,
            status_button,
            hotkey_ref,
            has_event_tap: !tap.is_null(),
            pet,
            sound_bank,
            canvas_size: init_canvas,
            pixmap: Pixmap::new(init_canvas, init_canvas).expect("pixmap"),
            panel_pixmap: Pixmap::new(
                ((PANEL_W as f32) * panel_dpi).round() as u32,
                ((PANEL_H as f32) * panel_dpi).round() as u32,
            )
            .expect("panel pixmap"),
            panel_dpi,
            panel_state,
            panel_open: false,
            panel_pos: (0.0, 0.0),
            panel_drag_offset: (0.0, 0.0),
            panel_dirty: false,
            last_panel_close: Instant::now() - Duration::from_secs(10),
            manual_loading: false,
            last_cursor: init_cursor,
            prev_buttons_mask: 0,
            last_tick: Instant::now(),
            sleep_skip: 0,
        });
        APP_STATE = Box::into_raw(state);

        let tick_cls = objc_allocateClassPair(cls(b"NSObject\0"), b"NyanTickTarget\0".as_ptr() as *const c_char, 0);
        if !tick_cls.is_null() {
            let _ = class_addMethod(
                tick_cls,
                sel(b"onTick:\0"),
                on_frame_tick as *const c_void,
                b"v@:@\0".as_ptr() as *const c_char,
            );
            objc_registerClassPair(tick_cls);
        }
        let tick_target = msg0(msg0(cls(b"NyanTickTarget\0"), sel(b"alloc\0")), sel(b"init\0"));
        let f_timer: extern "C" fn(Id, Sel, f64, Id, Sel, Id, bool) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let _timer = f_timer(
            cls(b"NSTimer\0"),
            sel(b"scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:\0"),
            1.0 / 60.0,
            tick_target,
            sel(b"onTick:\0"),
            null_mut(),
            true,
        );

        msg0_void(init_pool, sel(b"drain\0"));
        msg0_void(app, sel(b"run\0"));
    }
}
