//! Module MIDI : écoute le contrôleur et émet chaque message vers le frontend.
//!
//! Réutilise la logique de décodage validée dans `midi-probe/` (étape 1).
//! ⚠️ Sous Windows le port d'entrée est exclusif : Bome MIDI Translator (ou
//! tout autre logiciel qui écoute le SmartPAD) doit être fermé.

use std::sync::{Arc, Mutex};

use midir::{Ignore, MidiInput, MidiInputConnection};
use tauri::{AppHandle, Emitter};

use crate::engine::Engine;

/// Nom de l'événement émis vers le frontend à chaque message MIDI reçu.
pub const EVENT_MIDI_MESSAGE: &str = "midi-message";

/// Nom de l'événement émis lorsqu'un binding déclenche une action.
pub const EVENT_ACTION_FIRED: &str = "action-fired";

/// Notification d'action déclenchée, envoyée au frontend.
#[derive(Clone, serde::Serialize)]
pub struct ActionFired {
    /// Libellé du binding déclenché (saisi par l'utilisateur : jamais traduit).
    pub label: String,
    /// Résultat : code i18n + paramètres, traduits par le frontend.
    pub result: crate::msg::Msg,
    /// `true` si l'exécution a réussi.
    pub ok: bool,
}

/// Représentation d'un message MIDI, sérialisée vers le frontend.
#[derive(Clone, serde::Serialize)]
pub struct MidiEvent {
    /// Horodatage relatif en millisecondes (fourni par le driver).
    pub timestamp_ms: u64,
    /// Octets bruts en hexadécimal, ex. "92 24 7F".
    pub raw: String,
    /// Type décodé, sous forme de **code stable** : `"note_on"`,
    /// `"control_change"`… Le frontend s'en sert à la fois pour sa logique
    /// (détection des pads et des knobs) et pour l'affichage traduit du
    /// moniteur, via les clés `midi.*` du catalogue.
    pub kind: String,
    /// Canal MIDI 1..16 (None pour les messages système).
    pub channel: Option<u8>,
    /// Premier octet de données : note ou numéro de CC.
    pub data1: Option<u8>,
    /// Second octet de données : vélocité ou valeur.
    pub data2: Option<u8>,
}

/// Liste les noms des ports d'entrée MIDI disponibles (index = position).
pub fn list_ports() -> Result<Vec<String>, String> {
    let midi_in = MidiInput::new("smartpad-deck-list").map_err(|e| e.to_string())?;
    Ok(midi_in
        .ports()
        .iter()
        .map(|p| midi_in.port_name(p).unwrap_or_else(|_| "<inconnu>".into()))
        .collect())
}

/// Cherche l'index du port d'entrée du SmartPAD (nom contenant « smartpad »).
/// Renvoie `Ok(None)` si l'appareil n'est pas branché.
pub fn find_smartpad_port() -> Result<Option<usize>, String> {
    Ok(list_ports()?
        .iter()
        .position(|n| n.to_lowercase().contains("smartpad")))
}

/// Ouvre le port `port_index` et démarre l'écoute. Chaque message reçu est
/// émis vers le frontend via l'événement [`EVENT_MIDI_MESSAGE`].
///
/// Retourne le nom du port et la connexion (à garder en vie côté appelant).
pub fn start_listening(
    app: AppHandle,
    engine: Arc<Mutex<Engine>>,
    port_index: usize,
) -> Result<(String, MidiInputConnection<()>), String> {
    let mut midi_in = MidiInput::new("smartpad-deck-in").map_err(|e| e.to_string())?;
    midi_in.ignore(Ignore::None);

    let ports = midi_in.ports();
    let port = ports
        .get(port_index)
        .ok_or_else(|| "error.port_not_found".to_string())?;
    let name = midi_in.port_name(port).map_err(|e| e.to_string())?;

    let conn = midi_in
        .connect(
            port,
            "smartpad-deck-in",
            move |stamp, message, _| {
                // 0) Tout message venu de l'appareil vaut activité : repousse la
                //    veille des LED et les rallume si elles étaient éteintes.
                //    (Le SmartPAD n'émet rien au repos — ni Clock ni Active
                //    Sensing — donc aucun risque d'empêcher la veille.)
                crate::on_device_activity(&app);

                // 1) Monitoring : on remonte le message brut au frontend.
                let event = parse(stamp, message);
                let _ = app.emit(EVENT_MIDI_MESSAGE, event);

                // 2) Mapping : on cherche les bindings correspondants…
                let fired = match engine.lock() {
                    Ok(mut eng) => eng.process(message),
                    Err(_) => Vec::new(),
                };
                // …puis on exécute chaque action (hors du verrou).
                for f in fired {
                    let (ok, result) = match crate::actions::execute(&f.action, f.value, f.delta) {
                        Ok(msg) => (true, msg),
                        Err(err) => (false, err),
                    };
                    let _ = app.emit(
                        EVENT_ACTION_FIRED,
                        ActionFired {
                            label: f.label,
                            result,
                            ok,
                        },
                    );
                }
            },
            (),
        )
        .map_err(|e| e.to_string())?;

    Ok((name, conn))
}

/// Décode un message MIDI brut en [`MidiEvent`] sérialisable.
fn parse(stamp: u64, msg: &[u8]) -> MidiEvent {
    let timestamp_ms = stamp / 1000; // le driver fournit des microsecondes
    let raw = msg
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(" ");

    if msg.is_empty() {
        return MidiEvent {
            timestamp_ms,
            raw,
            kind: "empty".into(),
            channel: None,
            data1: None,
            data2: None,
        };
    }

    let status = msg[0];
    let data1 = msg.get(1).copied();
    let data2 = msg.get(2).copied();

    // Messages système (0xF0..0xFF) : pas de canal.
    if status >= 0xF0 {
        let kind = match status {
            0xF0 => "sysex_start",
            0xF7 => "sysex_end",
            0xF8 => "clock",
            0xFA => "start",
            0xFB => "continue",
            0xFC => "stop",
            0xFE => "active_sensing",
            0xFF => "reset",
            _ => "system",
        };
        return MidiEvent {
            timestamp_ms,
            raw,
            kind: kind.into(),
            channel: None,
            data1,
            data2,
        };
    }

    let channel = Some((status & 0x0F) + 1); // 1..16
    let kind = match status & 0xF0 {
        0x80 => "note_off",
        0x90 => {
            // Une Note On de vélocité 0 vaut Note Off : distinguée pour le
            // moniteur, mais ne doit pas déclencher un pad.
            if data2 == Some(0) {
                "note_on_zero"
            } else {
                "note_on"
            }
        }
        0xA0 => "aftertouch_poly",
        0xB0 => "control_change",
        0xC0 => "program_change",
        0xD0 => "aftertouch_channel",
        0xE0 => "pitch_bend",
        _ => "unknown",
    };

    MidiEvent {
        timestamp_ms,
        raw,
        kind: kind.into(),
        channel,
        data1,
        data2,
    }
}
