use std::cell::Cell;
use std::f32::consts::PI;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

use crate::species::sparrow::SparrowVariant;
use crate::species::SoundCue;

const SAMPLE_RATE: u32 = 22_050;

// Real CC0 cat vocalizations from Freesound (tuberatanka/110011 meow, cubilon/130968 purr).
const CAT_MEOW_WAV: &[u8] = include_bytes!("../../assets/sounds/cat/meow.wav");
const CAT_PURR_WAV: &[u8] = include_bytes!("../../assets/sounds/cat/purr.wav");

// Exclusive per-bird real chirp voice banks (3 distinct clips per SparrowVariant, zero cross-bird overlap).
const VOICE_TREE_SPARROW: [&[u8]; 3] = [
    include_bytes!("../../assets/sounds/sparrow/tree_sparrow_1.wav"),
    include_bytes!("../../assets/sounds/sparrow/tree_sparrow_2.wav"),
    include_bytes!("../../assets/sounds/sparrow/tree_sparrow_3.wav"),
];
const VOICE_LONG_TAILED_TIT: [&[u8]; 3] = [
    include_bytes!("../../assets/sounds/sparrow/long_tailed_tit_1.wav"),
    include_bytes!("../../assets/sounds/sparrow/long_tailed_tit_2.wav"),
    include_bytes!("../../assets/sounds/sparrow/long_tailed_tit_3.wav"),
];
const VOICE_BLACK_THROATED_TIT: [&[u8]; 3] = [
    include_bytes!("../../assets/sounds/sparrow/black_throated_tit_1.wav"),
    include_bytes!("../../assets/sounds/sparrow/black_throated_tit_2.wav"),
    include_bytes!("../../assets/sounds/sparrow/black_throated_tit_3.wav"),
];
const VOICE_AZURE_TIT: [&[u8]; 3] = [
    include_bytes!("../../assets/sounds/sparrow/azure_tit_1.wav"),
    include_bytes!("../../assets/sounds/sparrow/azure_tit_2.wav"),
    include_bytes!("../../assets/sounds/sparrow/azure_tit_3.wav"),
];
const VOICE_RED_WHISKERED_BULBUL: [&[u8]; 3] = [
    include_bytes!("../../assets/sounds/sparrow/red_whiskered_bulbul_1.wav"),
    include_bytes!("../../assets/sounds/sparrow/red_whiskered_bulbul_2.wav"),
    include_bytes!("../../assets/sounds/sparrow/red_whiskered_bulbul_3.wav"),
];
const VOICE_BARN_SWALLOW: [&[u8]; 3] = [
    include_bytes!("../../assets/sounds/sparrow/barn_swallow_1.wav"),
    include_bytes!("../../assets/sounds/sparrow/barn_swallow_2.wav"),
    include_bytes!("../../assets/sounds/sparrow/barn_swallow_3.wav"),
];
const VOICE_GREAT_TIT: [&[u8]; 3] = [
    include_bytes!("../../assets/sounds/sparrow/great_tit_1.wav"),
    include_bytes!("../../assets/sounds/sparrow/great_tit_2.wav"),
    include_bytes!("../../assets/sounds/sparrow/great_tit_3.wav"),
];
const VOICE_LONG_TAILED_SHRIKE: [&[u8]; 3] = [
    include_bytes!("../../assets/sounds/sparrow/long_tailed_shrike_1.wav"),
    include_bytes!("../../assets/sounds/sparrow/long_tailed_shrike_2.wav"),
    include_bytes!("../../assets/sounds/sparrow/long_tailed_shrike_3.wav"),
];

pub(crate) fn sparrow_variant_index(variant: SparrowVariant) -> usize {
    match variant {
        SparrowVariant::TreeSparrow => 0,
        SparrowVariant::LongTailedTit => 1,
        SparrowVariant::BlackThroatedTit => 2,
        SparrowVariant::AzureTit => 3,
        SparrowVariant::RedWhiskeredBulbul => 4,
        SparrowVariant::BarnSwallow => 5,
        SparrowVariant::GreatTit => 6,
        SparrowVariant::LongTailedShrike => 7,
    }
}

/// Returns the exclusive embedded WAV voice set belonging to a specific bird variant.
pub(crate) fn bird_voice_set(variant: SparrowVariant) -> &'static [&'static [u8]] {
    match variant {
        SparrowVariant::TreeSparrow => &VOICE_TREE_SPARROW,
        SparrowVariant::LongTailedTit => &VOICE_LONG_TAILED_TIT,
        SparrowVariant::BlackThroatedTit => &VOICE_BLACK_THROATED_TIT,
        SparrowVariant::AzureTit => &VOICE_AZURE_TIT,
        SparrowVariant::RedWhiskeredBulbul => &VOICE_RED_WHISKERED_BULBUL,
        SparrowVariant::BarnSwallow => &VOICE_BARN_SWALLOW,
        SparrowVariant::GreatTit => &VOICE_GREAT_TIT,
        SparrowVariant::LongTailedShrike => &VOICE_LONG_TAILED_SHRIKE,
    }
}

/// Lightweight in-memory WAV sound bank (embedded cat & bird WAVs + procedural effects, zero external files).
pub(super) struct SoundBank {
    pub enabled: bool,
    paw_tap: Vec<u8>,
    chirp: Vec<u8>,
    rng_state: Cell<u64>,
    last_bird_clip: Cell<[u8; 8]>,
    #[cfg(target_os = "macos")]
    active_sound: Cell<*mut std::ffi::c_void>,
}

impl SoundBank {
    pub fn new(enabled: bool) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            ^ 0xD1B5_4A32_D192_ED03;
        Self {
            enabled,
            paw_tap: build_paw_tap_wav(),
            chirp: build_chirp_wav(),
            rng_state: Cell::new(if seed == 0 { 1 } else { seed }),
            last_bird_clip: Cell::new([u8::MAX; 8]),
            #[cfg(target_os = "macos")]
            active_sound: Cell::new(std::ptr::null_mut()),
        }
    }

    fn next_rand(&self) -> u64 {
        let mut x = self.rng_state.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state.set(x);
        x
    }

    pub(crate) fn pick_bird_clip(&self, variant: SparrowVariant) -> &'static [u8] {
        let voices = bird_voice_set(variant);
        let n = voices.len();
        debug_assert!(n > 0);
        let slot = sparrow_variant_index(variant);
        let mut last = self.last_bird_clip.get();
        let prev = last[slot] as usize;
        let idx = if n > 1 && prev < n {
            // Pick uniformly among the remaining clips so consecutive chirps never sound identical.
            let step = (self.next_rand() as usize) % (n - 1);
            (prev + 1 + step) % n
        } else {
            (self.next_rand() as usize) % n
        };
        last[slot] = idx as u8;
        self.last_bird_clip.set(last);
        voices[idx]
    }

    pub fn play(&self, cue: SoundCue) {
        if !self.enabled {
            return;
        }
        let buf: &[u8] = match cue {
            SoundCue::Meow => CAT_MEOW_WAV,
            SoundCue::Purr => CAT_PURR_WAV,
            SoundCue::PawTap => &self.paw_tap,
            SoundCue::Chirp => &self.chirp,
            SoundCue::BirdChirp(variant) => self.pick_bird_clip(variant),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::species::sparrow::ALL_SPARROW_VARIANTS;
    use std::collections::HashSet;

    #[test]
    fn sparrow_voice_sets_are_exclusive_valid_wavs_and_randomize() {
        let bank = SoundBank::new(false);
        let mut seen_ptrs = HashSet::new();

        for &variant in &ALL_SPARROW_VARIANTS {
            let set = bird_voice_set(variant);
            assert_eq!(
                set.len(),
                3,
                "Expected 3 exclusive clips for {variant:?}, got {}",
                set.len()
            );

            for &wav in set {
                assert!(wav.len() > 4000, "Clip too short for {variant:?}: {} bytes", wav.len());
                assert_eq!(&wav[0..4], b"RIFF", "Missing RIFF header for {variant:?}");
                assert_eq!(&wav[8..12], b"WAVE", "Missing WAVE header for {variant:?}");
                let channels = u16::from_le_bytes([wav[22], wav[23]]);
                let sample_rate = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
                assert_eq!(channels, 1, "Expected mono WAV for {variant:?}");
                assert_eq!(sample_rate, 22_050, "Expected 22050 Hz WAV for {variant:?}");
                assert!(
                    seen_ptrs.insert(wav.as_ptr() as usize),
                    "Duplicate voice clip shared across bird variants!"
                );
            }

            // Draw 18 random chirps and verify no consecutive duplicates + multiple voices reached
            let mut prev_ptr = 0usize;
            let mut hit_ptrs = HashSet::new();
            for _ in 0..18 {
                let clip = bank.pick_bird_clip(variant);
                let ptr = clip.as_ptr() as usize;
                assert_ne!(ptr, prev_ptr, "Consecutive identical chirp for {variant:?}");
                assert!(
                    set.iter().any(|c| c.as_ptr() as usize == ptr),
                    "Picked clip outside {variant:?}'s exclusive voice set!"
                );
                prev_ptr = ptr;
                hit_ptrs.insert(ptr);
            }
            assert!(
                hit_ptrs.len() >= 2,
                "Random bird voice selector failed to vary clips for {variant:?}"
            );
        }

        assert_eq!(seen_ptrs.len(), 24, "Expected 24 distinct bird chirp clips total");
    }

    fn onset_ms(wav: &[u8]) -> f32 {
        let mut peak = 1i32;
        for chunk in wav[44..].chunks_exact(2) {
            let v = i16::from_le_bytes([chunk[0], chunk[1]]).unsigned_abs() as i32;
            if v > peak {
                peak = v;
            }
        }
        let thresh = (peak as f32 * 0.10) as i32;
        for (idx, chunk) in wav[44..].chunks_exact(2).enumerate() {
            let v = i16::from_le_bytes([chunk[0], chunk[1]]).unsigned_abs() as i32;
            if v >= thresh {
                return idx as f32 / (SAMPLE_RATE as f32 / 1000.0);
            }
        }
        999.0
    }

    #[test]
    fn cat_meow_and_purr_assets_are_valid_wavs() {
        for (label, wav) in [("meow", CAT_MEOW_WAV), ("purr", CAT_PURR_WAV)] {
            assert!(wav.len() > 20_000, "{label} WAV unexpectedly short: {} bytes", wav.len());
            assert_eq!(&wav[0..4], b"RIFF", "Missing RIFF header for {label}");
            assert_eq!(&wav[8..12], b"WAVE", "Missing WAVE header for {label}");
            let channels = u16::from_le_bytes([wav[22], wav[23]]);
            let sample_rate = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
            assert_eq!(channels, 1, "Expected mono WAV for {label}");
            assert_eq!(sample_rate, 22_050, "Expected 22050 Hz WAV for {label}");
        }
        assert!(
            onset_ms(CAT_MEOW_WAV) < 15.0,
            "Cat meow still has noticeable leading silence: {:.1} ms",
            onset_ms(CAT_MEOW_WAV)
        );
        for &variant in &ALL_SPARROW_VARIANTS {
            for &wav in bird_voice_set(variant) {
                assert!(
                    onset_ms(wav) < 15.0,
                    "Sparrow chirp for {variant:?} has leading silence: {:.1} ms",
                    onset_ms(wav)
                );
            }
        }
    }
}
