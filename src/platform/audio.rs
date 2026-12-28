use std::f32::consts::PI;

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

use crate::species::SoundCue;

const SAMPLE_RATE: u32 = 22_050;

/// Lightweight in-memory procedural WAV sound bank (zero external audio files, muted by default).
pub(super) struct SoundBank {
    pub enabled: bool,
    meow: Vec<u8>,
    purr: Vec<u8>,
    paw_tap: Vec<u8>,
    chirp: Vec<u8>,
    #[cfg(target_os = "macos")]
    active_sound: std::cell::Cell<*mut std::ffi::c_void>,
}

impl SoundBank {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            meow: build_meow_wav(),
            purr: build_purr_wav(),
            paw_tap: build_paw_tap_wav(),
            chirp: build_chirp_wav(),
            #[cfg(target_os = "macos")]
            active_sound: std::cell::Cell::new(std::ptr::null_mut()),
        }
    }

    pub fn play(&self, cue: SoundCue) {
        if !self.enabled {
            return;
        }
        let buf = match cue {
            SoundCue::Meow => &self.meow,
            SoundCue::Purr => &self.purr,
            SoundCue::PawTap => &self.paw_tap,
            SoundCue::Chirp => &self.chirp,
        };
        if buf.len() < 44 {
            return;
        }
        #[cfg(windows)]
        unsafe {
            // `SND_MEMORY | SND_ASYNC | SND_NODEFAULT`: plays directly from our static-lived heap buffer
            // without blocking the 60 FPS animation loop or ever falling back to Windows system ding.
            let _ = PlaySoundW(
                PCWSTR(buf.as_ptr() as *const u16),
                None,
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
        #[cfg(target_os = "macos")]
        {
            self.stop();
            let snd = unsafe { macos_play_wav(buf) };
            self.active_sound.set(snd);
        }
    }

    pub fn stop(&self) {
        #[cfg(windows)]
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_ASYNC);
        }
        #[cfg(target_os = "macos")]
        {
            let prev = self.active_sound.replace(std::ptr::null_mut());
            if !prev.is_null() {
                unsafe { macos_stop_and_release_sound(prev) };
            }
        }
    }
}

impl Drop for SoundBank {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(target_os = "macos")]
unsafe fn macos_play_wav(wav: &[u8]) -> *mut std::ffi::c_void {
    use std::ffi::c_void;
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const i8) -> *mut c_void;
        fn sel_registerName(name: *const i8) -> *mut c_void;
        fn objc_msgSend();
    }
    let cls_data = objc_getClass(b"NSData\0".as_ptr() as *const i8);
    let cls_sound = objc_getClass(b"NSSound\0".as_ptr() as *const i8);
    if cls_data.is_null() || cls_sound.is_null() {
        return std::ptr::null_mut();
    }
    let fn_data: extern "C" fn(*mut c_void, *mut c_void, *const c_void, usize) -> *mut c_void =
        std::mem::transmute(objc_msgSend as *const ());
    let fn_alloc: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
        std::mem::transmute(objc_msgSend as *const ());
    let fn_init: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
        std::mem::transmute(objc_msgSend as *const ());
    let fn_play: extern "C" fn(*mut c_void, *mut c_void) -> bool =
        std::mem::transmute(objc_msgSend as *const ());

    let sel_data = sel_registerName(b"dataWithBytes:length:\0".as_ptr() as *const i8);
    let sel_alloc = sel_registerName(b"alloc\0".as_ptr() as *const i8);
    let sel_init = sel_registerName(b"initWithData:\0".as_ptr() as *const i8);
    let sel_play = sel_registerName(b"play\0".as_ptr() as *const i8);

    let ns_data = fn_data(cls_data, sel_data, wav.as_ptr() as *const c_void, wav.len());
    if ns_data.is_null() {
        return std::ptr::null_mut();
    }
    let raw = fn_alloc(cls_sound, sel_alloc);
    if raw.is_null() {
        return std::ptr::null_mut();
    }
    let snd = fn_init(raw, sel_init, ns_data);
    if !snd.is_null() {
        let _ = fn_play(snd, sel_play);
    }
    snd
}

#[cfg(target_os = "macos")]
unsafe fn macos_stop_and_release_sound(snd: *mut std::ffi::c_void) {
    use std::ffi::c_void;
    #[link(name = "objc")]
    extern "C" {
        fn sel_registerName(name: *const i8) -> *mut c_void;
        fn objc_msgSend();
    }
    let fn_stop: extern "C" fn(*mut c_void, *mut c_void) -> bool =
        std::mem::transmute(objc_msgSend as *const ());
    let fn_rel: extern "C" fn(*mut c_void, *mut c_void) =
        std::mem::transmute(objc_msgSend as *const ());
    let _ = fn_stop(snd, sel_registerName(b"stop\0".as_ptr() as *const i8));
    fn_rel(snd, sel_registerName(b"release\0".as_ptr() as *const i8));
}

fn encode_wav_i16(samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat = PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // NumChannels = Mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // ByteRate
    out.extend_from_slice(&2u16.to_le_bytes()); // BlockAlign
    out.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Cute soft rising-then-falling kitten "mrr-ow~" formant sweep (260 ms).
fn build_meow_wav() -> Vec<u8> {
    let dur = 0.26_f32;
    let n = (SAMPLE_RATE as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    let mut phase = 0.0_f32;
    let mut phase2 = 0.0_f32;
    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        let u = t / dur;
        // Rise quickly from 520 Hz to 820 Hz ("mee-"), gently glide down to 460 Hz ("-ow")
        let freq = if u < 0.34 {
            520.0 + (u / 0.34) * 300.0
        } else {
            820.0 - ((u - 0.34) / 0.66).powf(0.85) * 360.0
        };
        let env = (u / 0.08).min(1.0) * ((1.0 - u) / 0.22).min(1.0);
        phase += 2.0 * PI * freq / SAMPLE_RATE as f32;
        phase2 += 2.0 * PI * (freq * 2.0) / SAMPLE_RATE as f32;
        let v = (phase.sin() * 0.72 + phase2.sin() * 0.22 + (phase * 3.0).sin() * 0.06) * env * 0.26;
        samples.push((v * 32767.0).clamp(-32767.0, 32767.0) as i16);
    }
    encode_wav_i16(&samples)
}

/// Cozy low-frequency feline purr rumble (26 Hz amplitude-modulated warmth, 380 ms).
fn build_purr_wav() -> Vec<u8> {
    let dur = 0.38_f32;
    let n = (SAMPLE_RATE as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        let u = t / dur;
        let env = (u / 0.14).min(1.0) * ((1.0 - u) / 0.26).min(1.0);
        let pulse = 0.55 + 0.45 * (2.0 * PI * 26.0 * t).sin();
        let carrier = (2.0 * PI * 86.0 * t).sin() * 0.65 + (2.0 * PI * 172.0 * t).sin() * 0.35;
        let v = carrier * pulse * env * 0.24;
        samples.push((v * 32767.0).clamp(-32767.0, 32767.0) as i16);
    }
    encode_wav_i16(&samples)
}

/// Soft gentle cushioned paw-pat / desk tap (55 ms).
fn build_paw_tap_wav() -> Vec<u8> {
    let dur = 0.055_f32;
    let n = (SAMPLE_RATE as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    let mut phase = 0.0_f32;
    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        let u = t / dur;
        let freq = 250.0 - u * 155.0;
        phase += 2.0 * PI * freq / SAMPLE_RATE as f32;
        let env = (u / 0.08).min(1.0) * (-u * 5.2).exp();
        let v = phase.sin() * env * 0.25;
        samples.push((v * 32767.0).clamp(-32767.0, 32767.0) as i16);
    }
    encode_wav_i16(&samples)
}

/// Bright cute double sparrow chirp ("chu-pi!", 150 ms — ready for Round Sparrow!).
fn build_chirp_wav() -> Vec<u8> {
    let dur = 0.15_f32;
    let n = (SAMPLE_RATE as f32 * dur) as usize;
    let mut samples = Vec::with_capacity(n);
    let mut phase = 0.0_f32;
    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        let u = t / dur;
        let (local_u, active) = if u < 0.44 {
            (u / 0.44, true)
        } else if u > 0.56 {
            ((u - 0.56) / 0.44, true)
        } else {
            (0.0, false)
        };
        if !active {
            samples.push(0);
            continue;
        }
        let freq = 2100.0 + local_u * 820.0;
        phase += 2.0 * PI * freq / SAMPLE_RATE as f32;
        let env = (local_u * PI).sin();
        let v = phase.sin() * env * 0.18;
        samples.push((v * 32767.0).clamp(-32767.0, 32767.0) as i16);
    }
    encode_wav_i16(&samples)
}
