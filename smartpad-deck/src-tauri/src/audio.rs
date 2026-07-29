//! Volume par application via les sessions audio Core Audio (WASAPI).
//!
//! Chaque application qui joue du son a une « session » ; on la retrouve par le
//! nom de son exécutable (ex. « Teams.exe ») et on règle son volume via
//! `ISimpleAudioVolume`.

use windows::core::{Interface, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FALSE};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// Ouvre le gestionnaire de sessions audio du périphérique de sortie par défaut.
unsafe fn session_manager() -> Result<IAudioSessionManager2, String> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
    let device = enumerator
        .GetDefaultAudioEndpoint(eRender, eConsole)
        .map_err(|e| e.to_string())?;
    device.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())
}

/// Nom de l'exécutable (ex. « foobar2000.exe ») d'un PID, ou None.
fn process_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut size = buf.len() as u32;
        let res = QueryFullProcessImageNameW(handle, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut size);
        let _ = CloseHandle(handle);
        res.ok()?;
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        full.rsplit(['\\', '/']).next().map(|s| s.to_string())
    }
}

/// Applique `f` à chaque session (contrôle + PID).
fn for_each_session(mut f: impl FnMut(&IAudioSessionControl2, u32)) -> Result<(), String> {
    unsafe {
        let mgr = session_manager()?;
        let enumr = mgr.GetSessionEnumerator().map_err(|e| e.to_string())?;
        let count = enumr.GetCount().map_err(|e| e.to_string())?;
        for i in 0..count {
            let ctrl = enumr.GetSession(i).map_err(|e| e.to_string())?;
            if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                f(&ctrl2, pid);
            }
        }
        Ok(())
    }
}

/// Erreur renvoyée quand l'application visée n'a aucune session dans le
/// mélangeur. C'est le seul échec de ce module destiné à l'utilisateur : il
/// porte donc un code i18n, que `actions.rs` complète avec le nom de l'app
/// (voir `msg.rs`). Les autres erreurs sont des messages COM bruts.
pub const ERR_APP_NOT_FOUND: &str = "error.app_not_in_mixer";

/// Liste les applications actuellement présentes dans le mélangeur (noms d'exe).
pub fn list_audio_sessions() -> Result<Vec<String>, String> {
    let mut set = std::collections::BTreeSet::new();
    for_each_session(|_, pid| {
        if let Some(name) = process_name(pid) {
            set.insert(name);
        }
    })?;
    Ok(set.into_iter().collect())
}

/// Règle le volume (absolu) de l'application `app` (nom d'exe).
pub fn set_app_volume(app: &str, scalar: f32) -> Result<(), String> {
    let target = app.to_lowercase();
    let scalar = scalar.clamp(0.0, 1.0);
    let mut found = false;
    for_each_session(|ctrl2, pid| {
        if process_name(pid).map(|n| n.to_lowercase()).as_deref() == Some(target.as_str()) {
            if let Ok(vol) = ctrl2.cast::<ISimpleAudioVolume>() {
                unsafe {
                    let _ = vol.SetMasterVolume(scalar, std::ptr::null());
                }
                found = true;
            }
        }
    })?;
    if found {
        Ok(())
    } else {
        Err(ERR_APP_NOT_FOUND.to_string())
    }
}

/// Ajuste le volume de l'application `app` relativement au niveau actuel.
pub fn adjust_app_volume(app: &str, delta: f32) -> Result<f32, String> {
    let target = app.to_lowercase();
    let mut result: Option<f32> = None;
    for_each_session(|ctrl2, pid| {
        if process_name(pid).map(|n| n.to_lowercase()).as_deref() == Some(target.as_str()) {
            if let Ok(vol) = ctrl2.cast::<ISimpleAudioVolume>() {
                unsafe {
                    if let Ok(current) = vol.GetMasterVolume() {
                        let nv = (current + delta).clamp(0.0, 1.0);
                        let _ = vol.SetMasterVolume(nv, std::ptr::null());
                        result = Some(nv);
                    }
                }
            }
        }
    })?;
    result.ok_or_else(|| ERR_APP_NOT_FOUND.to_string())
}
