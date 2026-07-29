//! Feedback LED : envoie du MIDI VERS le SmartPAD pour colorer les pads.
//!
//! Spec (manuel) : allumer `90 <padID> <couleur>`, éteindre `80 <padID> 00`.
//! padID = ligne*16 + colonne (grille 8×8, mode Clip). La vélocité code la
//! couleur. Il faut éteindre un pad avant de changer sa couleur.

use midir::{MidiOutput, MidiOutputConnection};

use crate::config::{Config, MatchKind};

/// Ouvre une connexion de sortie vers le SmartPAD.
pub fn open_output() -> Result<MidiOutputConnection, String> {
    let out = MidiOutput::new("smartpad-deck-out").map_err(|e| e.to_string())?;
    let ports = out.ports();
    let port = ports
        .iter()
        .find(|p| {
            out.port_name(p)
                .map(|n| n.to_lowercase().contains("smartpad"))
                .unwrap_or(false)
        })
        .ok_or_else(|| "Port de SORTIE « SmartPAD » introuvable.".to_string())?;
    out.connect(port, "smartpad-deck-out")
        .map_err(|e| e.to_string())
}

/// Traduit un nom de couleur en vélocité MIDI (milieu de plage du manuel).
/// Renvoie `None` pour « éteint » ou un nom inconnu.
pub fn color_velocity(name: &str) -> Option<u8> {
    Some(match name.trim().to_lowercase().as_str() {
        "rouge" | "red" => 0x7F,
        "vert" | "green" => 0x60,
        "bleu" | "blue" => 0x50,
        "violet" | "purple" => 0x40,
        "cyan" => 0x30,
        "jaune" | "yellow" => 0x20,
        "blanc" | "white" => 0x10,
        _ => return None,
    })
}

/// Éteint toute la grille 8×8.
pub fn clear_all(conn: &mut MidiOutputConnection) -> Result<(), String> {
    for row in 0..8u8 {
        for col in 0..8u8 {
            conn.send(&[0x80, row * 16 + col, 0x00])
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Définit la couleur d'un seul pad (éteint d'abord, comme exigé par le manuel).
pub fn set_one(conn: &mut MidiOutputConnection, pad: u8, color: &str) -> Result<(), String> {
    conn.send(&[0x80, pad, 0x00]).map_err(|e| e.to_string())?;
    if let Some(vel) = color_velocity(color) {
        conn.send(&[0x90, pad, vel]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Applique toutes les couleurs de la config : éteint tout puis rallume chaque
/// pad (binding Note On) selon sa couleur.
pub fn apply(conn: &mut MidiOutputConnection, config: &Config) -> Result<(), String> {
    clear_all(conn)?;
    light_configured(conn, config)
}

/// Rallume uniquement les pads configurés, **sans éteindre la grille**.
///
/// Sert au rafraîchissement périodique : renvoyer sa couleur actuelle à une LED
/// déjà allumée ne produit aucun scintillement, tandis qu'une LED éteinte par un
/// passage en mode Set du SmartPAD se rallume.
pub fn light_configured(
    conn: &mut MidiOutputConnection,
    config: &Config,
) -> Result<(), String> {
    for b in &config.bindings {
        if !b.enabled || b.matcher.kind != MatchKind::NoteOn {
            continue;
        }
        if let Some(color) = &b.color {
            if let Some(vel) = color_velocity(color) {
                conn.send(&[0x90, b.matcher.number, vel])
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}
