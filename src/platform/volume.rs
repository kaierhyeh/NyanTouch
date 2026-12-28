use std::sync::Arc;

use windows::core::{implement, Result};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};

/// Zero-keyboard-hook Windows Core Audio volume observer (`IAudioEndpointVolumeCallback`).
/// Completely replaces `WH_KEYBOARD_LL` so NyanTouch triggers zero keylogger AV heuristics while
/// still reacting to hardware volume keys, headset wheels, and taskbar volume slider changes!
#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCallback {
    on_change: Arc<dyn Fn(bool) + Send + Sync>,
}

impl IAudioEndpointVolumeCallback_Impl for VolumeCallback_Impl {
    fn OnNotify(&self, pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if !pnotify.is_null() {
            let data = unsafe { &*pnotify };
            let loud = !data.bMuted.as_bool() && data.fMasterVolume > 0.005;
            (self.on_change)(loud);
        }
        Ok(())
    }
}

pub(super) struct VolumeMonitor {
    endpoint: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
    com_inited: bool,
}

impl VolumeMonitor {
    /// Registers a Core Audio endpoint volume callback on the default audio render device.
    /// Returns `None` gracefully if no audio output device exists (e.g. headless machine).
    pub fn start(on_change: impl Fn(bool) + Send + Sync + 'static) -> Option<Self> {
        unsafe {
            let com_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let com_inited = com_hr.is_ok();

            let enumerator: IMMDeviceEnumerator =
                match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
                    Ok(e) => e,
                    Err(_) => {
                        if com_inited {
                            CoUninitialize();
                        }
                        return None;
                    }
                };
            let device = match enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
                Ok(d) => d,
                Err(_) => {
                    if com_inited {
                        CoUninitialize();
                    }
                    return None;
                }
            };
            let endpoint: IAudioEndpointVolume = match device.Activate(CLSCTX_ALL, None) {
                Ok(ep) => ep,
                Err(_) => {
                    if com_inited {
                        CoUninitialize();
                    }
                    return None;
                }
            };

            let callback: IAudioEndpointVolumeCallback = VolumeCallback {
                on_change: Arc::new(on_change),
            }
            .into();

            if endpoint.RegisterControlChangeNotify(&callback).is_err() {
                if com_inited {
                    CoUninitialize();
                }
                return None;
            }

            Some(Self {
                endpoint,
                callback,
                com_inited,
            })
        }
    }
}

impl Drop for VolumeMonitor {
    fn drop(&mut self) {
        unsafe {
            let _ = self.endpoint.UnregisterControlChangeNotify(&self.callback);
            if self.com_inited {
                CoUninitialize();
            }
        }
    }
}
