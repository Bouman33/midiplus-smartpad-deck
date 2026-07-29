//! Contrôle du volume système Windows via Core Audio (WASAPI).
//!
//! - `set_master_volume` : règle le volume absolu (0.0..1.0).
//! - `adjust_master_volume` : ajuste **relativement** au volume actuel (knob).
//!
//! L'objet Core Audio est mis en cache par thread (le callback MIDI tourne
//! toujours sur le même thread) pour éviter de recréer les objets COM à chaque
//! message et garder le knob fluide.

use std::cell::RefCell;

use windows::Win32::Foundation::BOOL;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};

thread_local! {
    static ENDPOINT: RefCell<Option<IAudioEndpointVolume>> = const { RefCell::new(None) };
    static MIC_ENDPOINT: RefCell<Option<IAudioEndpointVolume>> = const { RefCell::new(None) };
}

/// Ouvre l'endpoint volume du périphérique par défaut d'un flux donné.
unsafe fn open_endpoint(flow: windows::Win32::Media::Audio::EDataFlow) -> Result<IAudioEndpointVolume, String> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
    let device = enumerator
        .GetDefaultAudioEndpoint(flow, eConsole)
        .map_err(|e| e.to_string())?;
    device.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())
}

/// Exécute `f` avec l'endpoint de sortie (caché par thread).
fn with_endpoint<T>(
    f: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T>,
) -> Result<T, String> {
    ENDPOINT.with(|cell| unsafe {
        if cell.borrow().is_none() {
            *cell.borrow_mut() = Some(open_endpoint(eRender)?);
        }
        let result = {
            let guard = cell.borrow();
            f(guard.as_ref().unwrap())
        };
        result.map_err(|e| {
            *cell.borrow_mut() = None;
            e.to_string()
        })
    })
}

/// Exécute `f` avec l'endpoint du micro (capture, caché par thread).
fn with_mic_endpoint<T>(
    f: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T>,
) -> Result<T, String> {
    MIC_ENDPOINT.with(|cell| unsafe {
        if cell.borrow().is_none() {
            *cell.borrow_mut() = Some(open_endpoint(eCapture)?);
        }
        let result = {
            let guard = cell.borrow();
            f(guard.as_ref().unwrap())
        };
        result.map_err(|e| {
            *cell.borrow_mut() = None;
            e.to_string()
        })
    })
}

/// Règle le volume du micro (absolu, 0.0..1.0).
pub fn set_mic_volume(scalar: f32) -> Result<(), String> {
    let scalar = scalar.clamp(0.0, 1.0);
    with_mic_endpoint(|ep| unsafe { ep.SetMasterVolumeLevelScalar(scalar, std::ptr::null()) })
}

/// Ajuste le volume du micro relativement au niveau actuel. Retourne le nouveau niveau.
pub fn adjust_mic_volume(delta: f32) -> Result<f32, String> {
    with_mic_endpoint(|ep| unsafe {
        let current = ep.GetMasterVolumeLevelScalar()?;
        let target = (current + delta).clamp(0.0, 1.0);
        ep.SetMasterVolumeLevelScalar(target, std::ptr::null())?;
        Ok(target)
    })
}

/// Règle le volume maître absolu. `scalar` borné à [0.0, 1.0].
pub fn set_master_volume(scalar: f32) -> Result<(), String> {
    let scalar = scalar.clamp(0.0, 1.0);
    with_endpoint(|ep| unsafe { ep.SetMasterVolumeLevelScalar(scalar, std::ptr::null()) })
}

/// Ajuste le volume maître **relativement** au niveau actuel. Retourne le
/// nouveau niveau (0.0..1.0). Un premier appel avec `delta` = 0 laisse le
/// volume inchangé : le knob « prend la main » à partir du volume Windows actuel.
pub fn adjust_master_volume(delta: f32) -> Result<f32, String> {
    with_endpoint(|ep| unsafe {
        let current = ep.GetMasterVolumeLevelScalar()?;
        let target = (current + delta).clamp(0.0, 1.0);
        ep.SetMasterVolumeLevelScalar(target, std::ptr::null())?;
        Ok(target)
    })
}

/// Bascule le mute du microphone (périphérique de capture par défaut).
/// Retourne le nouvel état (`true` = coupé). Non caché : appel peu fréquent.
pub fn toggle_mic_mute() -> Result<bool, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .map_err(|e| e.to_string())?;
        let ep: IAudioEndpointVolume =
            device.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())?;
        let muted = ep.GetMute().map_err(|e| e.to_string())?.as_bool();
        let new_state = !muted;
        ep.SetMute(BOOL::from(new_state), std::ptr::null())
            .map_err(|e| e.to_string())?;
        Ok(new_state)
    }
}
