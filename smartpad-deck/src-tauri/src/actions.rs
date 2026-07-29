//! Exécuteur d'actions : traduit une [`Action`] de la config en effet système
//! (frappe clavier via `enigo`, lancement d'application, volume).

use enigo::{Direction, Enigo, Key, Keyboard, Settings};

use crate::config::Action;
use crate::msg::Msg;

/// Pourcentage affichable à partir d'un scalaire 0.0..1.0.
fn pct(scalar: f32) -> String {
    ((scalar * 100.0).round() as i32).to_string()
}

/// Traduit une erreur du mélangeur : le cas « application absente » a un code
/// i18n, tout le reste est une erreur système remontée telle quelle.
fn audio_err(app: &str, e: String) -> Msg {
    if e == crate::audio::ERR_APP_NOT_FOUND {
        Msg::with("error.app_not_in_mixer", vec![app.to_string()])
    } else {
        Msg::raw(e)
    }
}

/// Exécute une action.
/// - `value` = valeur brute (vélocité d'un pad, ou valeur 0..127 d'un CC).
/// - `delta` = variation du CC depuis le dernier message (knob relatif).
///
/// Retourne un [`Msg`] décrivant ce qui a été fait — un code, pas une phrase :
/// c'est le frontend qui traduit (voir `msg.rs`).
pub fn execute(action: &Action, value: u8, delta: i32) -> Result<Msg, Msg> {
    match action {
        Action::Keystroke { keys } => keystroke(keys),
        Action::LaunchApp { path, args } => launch(path, args),
        Action::OpenUrl { url } => open_target(url),
        Action::OpenFolder { path } => open_target(path),
        Action::OpenFile { path } => open_target(path),
        Action::VolumeUp => tap(Key::VolumeUp).map(|_| Msg::new("result.volume_up")),
        Action::VolumeDown => tap(Key::VolumeDown).map(|_| Msg::new("result.volume_down")),
        Action::VolumeMute => tap(Key::VolumeMute).map(|_| Msg::new("result.volume_mute")),
        Action::MicToggle => {
            let muted = crate::volume::toggle_mic_mute().map_err(Msg::raw)?;
            Ok(Msg::new(if muted {
                "result.mic_muted"
            } else {
                "result.mic_unmuted"
            }))
        }
        // Knob relatif : ajuste le volume à partir du niveau Windows actuel.
        Action::VolumeKnob => {
            let new_level =
                crate::volume::adjust_master_volume(delta as f32 / 127.0).map_err(Msg::raw)?;
            Ok(Msg::with("result.volume_pct", vec![pct(new_level)]))
        }
        // Knob absolu : la position (0..127) règle directement le volume.
        Action::VolumeSet => {
            let scalar = value as f32 / 127.0;
            crate::volume::set_master_volume(scalar)
                .map_err(Msg::raw)
                .map(|_| Msg::with("result.volume_pct", vec![pct(scalar)]))
        }
        // Volume d'une application précise (mélangeur).
        Action::AppVolume { app, absolute } => {
            if *absolute {
                let scalar = value as f32 / 127.0;
                crate::audio::set_app_volume(app, scalar)
                    .map_err(|e| audio_err(app, e))
                    .map(|_| Msg::with("result.app_volume_pct", vec![app.clone(), pct(scalar)]))
            } else {
                let nv = crate::audio::adjust_app_volume(app, delta as f32 / 127.0)
                    .map_err(|e| audio_err(app, e))?;
                Ok(Msg::with(
                    "result.app_volume_pct",
                    vec![app.clone(), pct(nv)],
                ))
            }
        }
        // Volume du micro.
        Action::MicVolume { absolute } => {
            if *absolute {
                let scalar = value as f32 / 127.0;
                crate::volume::set_mic_volume(scalar)
                    .map_err(Msg::raw)
                    .map(|_| Msg::with("result.mic_pct", vec![pct(scalar)]))
            } else {
                let nv =
                    crate::volume::adjust_mic_volume(delta as f32 / 127.0).map_err(Msg::raw)?;
                Ok(Msg::with("result.mic_pct", vec![pct(nv)]))
            }
        }
        // Défilement / zoom via la molette (relatif) ou jog continu (absolu).
        Action::Scroll { zoom, absolute } => {
            if *absolute {
                crate::jog::set_jog(value, *zoom);
                Ok(Msg::new("result.jog"))
            } else if delta == 0 {
                Ok(Msg::new("result.scroll"))
            } else {
                // Sensibilité : ~2 crans de molette par unité de CC (borné).
                let steps = (delta.abs() * 2).clamp(1, 20);
                let amount = if delta > 0 { -steps } else { steps };
                crate::jog::do_scroll(amount, *zoom)
                    .map_err(Msg::raw)
                    .map(|_| Msg::new("result.scroll"))
            }
        }
        Action::MediaPlayPause => {
            tap(Key::MediaPlayPause).map(|_| Msg::new("result.media_play_pause"))
        }
        Action::MediaNext => tap(Key::MediaNextTrack).map(|_| Msg::new("result.media_next")),
        Action::MediaPrev => tap(Key::MediaPrevTrack).map(|_| Msg::new("result.media_prev")),
    }
}

/// Ouvre une URL / un fichier / un dossier avec le gestionnaire par défaut
/// (via `ShellExecuteW` sous Windows : gère documents, chemins Unicode, OneDrive).
#[cfg(windows)]
fn open_target(target: &str) -> Result<Msg, Msg> {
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
        Ok(Msg::with("result.opened", vec![target.to_string()]))
    } else {
        Err(Msg::with(
            "error.open_failed",
            vec![target.to_string(), (inst.0 as isize).to_string()],
        ))
    }
}

#[cfg(not(windows))]
fn open_target(target: &str) -> Result<Msg, Msg> {
    open::that(target)
        .map_err(|e| Msg::with("error.open_failed", vec![target.to_string(), e.to_string()]))?;
    Ok(Msg::with("result.opened", vec![target.to_string()]))
}

/// Envoie une combinaison de touches : maintient les modificateurs enfoncés,
/// clique les touches principales, puis relâche les modificateurs.
fn keystroke(keys: &[String]) -> Result<Msg, Msg> {
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| Msg::raw(e.to_string()))?;

    let modifiers: Vec<&String> = keys.iter().filter(|k| is_modifier(k)).collect();
    let mains: Vec<&String> = keys.iter().filter(|k| !is_modifier(k)).collect();

    for m in &modifiers {
        enigo
            .key(parse_key(m)?, Direction::Press)
            .map_err(|e| Msg::raw(e.to_string()))?;
    }
    for main in &mains {
        enigo
            .key(parse_key(main)?, Direction::Click)
            .map_err(|e| Msg::raw(e.to_string()))?;
    }
    // Relâche dans l'ordre inverse.
    for m in modifiers.iter().rev() {
        enigo
            .key(parse_key(m)?, Direction::Release)
            .map_err(|e| Msg::raw(e.to_string()))?;
    }

    Ok(Msg::with("result.keystroke", vec![keys.join("+")]))
}

/// Lance un exécutable (avec arguments). En cas d'échec (ex. raccourci .lnk,
/// document), tente l'ouverture via le gestionnaire par défaut.
fn launch(path: &str, args: &[String]) -> Result<Msg, Msg> {
    match std::process::Command::new(path).args(args).spawn() {
        Ok(_) => Ok(Msg::with("result.launched", vec![path.to_string()])),
        Err(_) => open::that(path)
            .map(|_| Msg::with("result.opened", vec![path.to_string()]))
            .map_err(|e| {
                Msg::with(
                    "error.launch_failed",
                    vec![path.to_string(), e.to_string()],
                )
            }),
    }
}

/// Presse puis relâche une touche unique.
fn tap(key: Key) -> Result<(), Msg> {
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| Msg::raw(e.to_string()))?;
    enigo
        .key(key, Direction::Click)
        .map_err(|e| Msg::raw(e.to_string()))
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
fn parse_key(token: &str) -> Result<Key, Msg> {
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
                n => return Err(Msg::with("error.unknown_fkey", vec![n.to_string()])),
            }
        }
        // Caractère unique (lettre / chiffre / symbole).
        s if s.chars().count() == 1 => Key::Unicode(s.chars().next().unwrap()),
        other => return Err(Msg::with("error.unknown_key", vec![other.to_string()])),
    };
    Ok(key)
}
