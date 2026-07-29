//! Exécuteur d'actions : traduit une [`Action`] de la config en effet système
//! (frappe clavier via `enigo`, lancement d'application, volume).

use enigo::{Direction, Enigo, Key, Keyboard, Settings};

use crate::config::Action;

/// Exécute une action.
/// - `value` = valeur brute (vélocité d'un pad, ou valeur 0..127 d'un CC).
/// - `delta` = variation du CC depuis le dernier message (knob relatif).
/// Retourne un libellé de ce qui a été fait (pour le log / le retour UI).
pub fn execute(action: &Action, value: u8, delta: i32) -> Result<String, String> {
    match action {
        Action::Keystroke { keys } => keystroke(keys),
        Action::LaunchApp { path, args } => launch(path, args),
        Action::OpenUrl { url } => open_target(url),
        Action::OpenFolder { path } => open_target(path),
        Action::OpenFile { path } => open_target(path),
        Action::VolumeUp => tap(Key::VolumeUp).map(|_| "Volume +".to_string()),
        Action::VolumeDown => tap(Key::VolumeDown).map(|_| "Volume -".to_string()),
        Action::VolumeMute => tap(Key::VolumeMute).map(|_| "Sourdine".to_string()),
        Action::MicToggle => {
            let muted = crate::volume::toggle_mic_mute()?;
            Ok(if muted { "Micro coupé".into() } else { "Micro activé".into() })
        }
        // Knob relatif : ajuste le volume à partir du niveau Windows actuel.
        Action::VolumeKnob => {
            let new_level = crate::volume::adjust_master_volume(delta as f32 / 127.0)?;
            Ok(format!("Volume {}%", (new_level * 100.0).round() as i32))
        }
        // Knob absolu : la position (0..127) règle directement le volume.
        Action::VolumeSet => {
            let scalar = value as f32 / 127.0;
            crate::volume::set_master_volume(scalar)
                .map(|_| format!("Volume {}%", (scalar * 100.0).round() as i32))
        }
        // Volume d'une application précise (mélangeur).
        Action::AppVolume { app, absolute } => {
            if *absolute {
                let scalar = value as f32 / 127.0;
                crate::audio::set_app_volume(app, scalar)
                    .map(|_| format!("{app} {}%", (scalar * 100.0).round() as i32))
            } else {
                let nv = crate::audio::adjust_app_volume(app, delta as f32 / 127.0)?;
                Ok(format!("{app} {}%", (nv * 100.0).round() as i32))
            }
        }
        // Volume du micro.
        Action::MicVolume { absolute } => {
            if *absolute {
                let scalar = value as f32 / 127.0;
                crate::volume::set_mic_volume(scalar)
                    .map(|_| format!("Micro {}%", (scalar * 100.0).round() as i32))
            } else {
                let nv = crate::volume::adjust_mic_volume(delta as f32 / 127.0)?;
                Ok(format!("Micro {}%", (nv * 100.0).round() as i32))
            }
        }
        // Défilement / zoom via la molette (relatif) ou jog continu (absolu).
        Action::Scroll { zoom, absolute } => {
            if *absolute {
                crate::jog::set_jog(value, *zoom);
                Ok("Jog".to_string())
            } else if delta == 0 {
                Ok("Défilement".to_string())
            } else {
                // Sensibilité : ~2 crans de molette par unité de CC (borné).
                let steps = (delta.abs() * 2).clamp(1, 20);
                let amount = if delta > 0 { -steps } else { steps };
                crate::jog::do_scroll(amount, *zoom).map(|_| "Défilement".to_string())
            }
        }
        Action::MediaPlayPause => tap(Key::MediaPlayPause).map(|_| "Lecture/Pause".to_string()),
        Action::MediaNext => tap(Key::MediaNextTrack).map(|_| "Piste suivante".to_string()),
        Action::MediaPrev => tap(Key::MediaPrevTrack).map(|_| "Piste précédente".to_string()),
    }
}

/// Ouvre une URL / un fichier / un dossier avec le gestionnaire par défaut
/// (via `ShellExecuteW` sous Windows : gère documents, chemins Unicode, OneDrive).
#[cfg(windows)]
fn open_target(target: &str) -> Result<String, String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let file = HSTRING::from(target);
    let verb = HSTRING::from("open");
    let inst = unsafe {
        ShellExecuteW(None, &verb, &file, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
    };
    // ShellExecuteW renvoie une valeur > 32 en cas de succès.
    if inst.0 as isize > 32 {
        Ok(format!("Ouverture {target}"))
    } else {
        Err(format!("Ouverture impossible de « {target} » (code {})", inst.0 as isize))
    }
}

#[cfg(not(windows))]
fn open_target(target: &str) -> Result<String, String> {
    open::that(target).map_err(|e| format!("Ouverture impossible de « {target} » : {e}"))?;
    Ok(format!("Ouverture {target}"))
}

/// Envoie une combinaison de touches : maintient les modificateurs enfoncés,
/// clique les touches principales, puis relâche les modificateurs.
fn keystroke(keys: &[String]) -> Result<String, String> {
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;

    let modifiers: Vec<&String> = keys.iter().filter(|k| is_modifier(k)).collect();
    let mains: Vec<&String> = keys.iter().filter(|k| !is_modifier(k)).collect();

    for m in &modifiers {
        enigo
            .key(parse_key(m)?, Direction::Press)
            .map_err(|e| e.to_string())?;
    }
    for main in &mains {
        enigo
            .key(parse_key(main)?, Direction::Click)
            .map_err(|e| e.to_string())?;
    }
    // Relâche dans l'ordre inverse.
    for m in modifiers.iter().rev() {
        enigo
            .key(parse_key(m)?, Direction::Release)
            .map_err(|e| e.to_string())?;
    }

    Ok(format!("Keystroke {}", keys.join("+")))
}

/// Lance un exécutable (avec arguments). En cas d'échec (ex. raccourci .lnk,
/// document), tente l'ouverture via le gestionnaire par défaut.
fn launch(path: &str, args: &[String]) -> Result<String, String> {
    match std::process::Command::new(path).args(args).spawn() {
        Ok(_) => Ok(format!("Lancement {path}")),
        Err(_) => open::that(path)
            .map(|_| format!("Ouverture {path}"))
            .map_err(|e| format!("Lancement impossible de « {path} » : {e}")),
    }
}

/// Presse puis relâche une touche unique.
fn tap(key: Key) -> Result<(), String> {
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
    enigo.key(key, Direction::Click).map_err(|e| e.to_string())
}

/// Un token est-il un modificateur (maintenu pendant la touche principale) ?
fn is_modifier(token: &str) -> bool {
    matches!(
        token.to_lowercase().as_str(),
        "meta" | "win" | "windows" | "super" | "cmd"
            | "ctrl" | "control"
            | "shift"
            | "alt" | "option"
    )
}

/// Traduit un token texte en touche `enigo`.
fn parse_key(token: &str) -> Result<Key, String> {
    let t = token.to_lowercase();
    let key = match t.as_str() {
        "meta" | "win" | "windows" | "super" | "cmd" => Key::Meta,
        "ctrl" | "control" => Key::Control,
        "shift" => Key::Shift,
        "alt" | "option" => Key::Alt,
        "enter" | "return" => Key::Return,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "esc" | "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "volumeup" => Key::VolumeUp,
        "volumedown" => Key::VolumeDown,
        "volumemute" | "mute" => Key::VolumeMute,
        // F1..F12
        f if f.starts_with('f') && f[1..].parse::<u8>().is_ok() => {
            match f[1..].parse::<u8>().unwrap() {
                1 => Key::F1,
                2 => Key::F2,
                3 => Key::F3,
                4 => Key::F4,
                5 => Key::F5,
                6 => Key::F6,
                7 => Key::F7,
                8 => Key::F8,
                9 => Key::F9,
                10 => Key::F10,
                11 => Key::F11,
                12 => Key::F12,
                n => return Err(format!("Touche fonction inconnue : F{n}")),
            }
        }
        // Caractère unique (lettre / chiffre / symbole).
        s if s.chars().count() == 1 => Key::Unicode(s.chars().next().unwrap()),
        other => return Err(format!("Touche inconnue : « {other} »")),
    };
    Ok(key)
}
