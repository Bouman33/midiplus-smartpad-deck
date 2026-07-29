//! led-probe — Test du feedback LED du Midiplus SmartPAD (MIDI OUT).
//!
//! Ouvre le port de SORTIE vers le SmartPAD et allume les pads en couleur,
//! selon la spec du manuel :
//!   Allumer : 0x90 <padID> <couleur>   Éteindre : 0x80 <padID> 0x00
//!   padID = ligne*16 + colonne (grille 8×8, mode Clip)
//!   La vélocité code la couleur (voir COLORS ci-dessous).
//!
//! ⚠️ Mets le SmartPAD en mode Clip et ferme Bome MIDI Translator.
//!
//! Usage :
//!   cargo run            -> démo : balaye la grille en couleurs, tient 6 s, éteint
//!   cargo run -- 12      -> tient 12 s avant d'éteindre

use std::error::Error;
use std::thread;
use std::time::Duration;

use midir::{MidiOutput, MidiOutputConnection};

/// (nom, vélocité) — vélocité au milieu de chaque plage de couleur du manuel.
const COLORS: &[(&str, u8)] = &[
    ("rouge", 0x7F),
    ("vert", 0x60),
    ("bleu", 0x50),
    ("violet", 0x40),
    ("cyan", 0x30),
    ("jaune", 0x20),
    ("blanc", 0x10),
    ("rouge", 0x7F),
];

fn main() {
    if let Err(err) = run() {
        eprintln!("\n[ERREUR] {}", err);
        eprintln!("Astuce : ferme Bome, mets le SmartPAD en mode Clip, et vérifie");
        eprintln!("         qu'un port de SORTIE « SmartPAD » est bien présent.");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let hold_secs: u64 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(6);

    let midi_out = MidiOutput::new("led-probe")?;
    let ports = midi_out.ports();
    if ports.is_empty() {
        return Err("Aucun port de SORTIE MIDI détecté.".into());
    }

    println!("=== Ports de SORTIE MIDI détectés ===");
    for (i, p) in ports.iter().enumerate() {
        let name = midi_out.port_name(p).unwrap_or_else(|_| "<inconnu>".into());
        println!("  [{}] {}", i, name);
    }
    println!();

    let idx = ports
        .iter()
        .position(|p| {
            midi_out
                .port_name(p)
                .map(|n| n.to_lowercase().contains("smartpad"))
                .unwrap_or(false)
        })
        .unwrap_or(0);
    let port = &ports[idx];
    let name = midi_out.port_name(port)?;
    println!("Connexion au port de sortie [{}] : {}", idx, name);

    let mut conn = midi_out.connect(port, "led-probe-out")?;

    // 1) On part propre : tout éteindre.
    println!("Extinction de tous les pads…");
    clear_all(&mut conn)?;
    thread::sleep(Duration::from_millis(300));

    // 2) Balayage : chaque ligne dans une couleur, avec un effet de sweep.
    println!("Allumage de la grille 8×8, une couleur par ligne :");
    for (row, (color_name, velocity)) in COLORS.iter().enumerate() {
        for col in 0..8u8 {
            let pad = (row as u8) * 16 + col;
            led_on(&mut conn, pad, *velocity)?;
        }
        println!("  ligne {} → {}", row, color_name);
        thread::sleep(Duration::from_millis(180));
    }

    // 3) On maintient la grille allumée.
    println!("Grille allumée — regarde le SmartPAD ! (maintien {} s)", hold_secs);
    thread::sleep(Duration::from_secs(hold_secs));

    // 4) Extinction finale.
    println!("Extinction…");
    clear_all(&mut conn)?;
    thread::sleep(Duration::from_millis(200));

    println!("Terminé.");
    Ok(())
}

/// Allume un pad (Note On, vélocité = couleur).
fn led_on(conn: &mut MidiOutputConnection, pad: u8, velocity: u8) -> Result<(), Box<dyn Error>> {
    conn.send(&[0x90, pad, velocity])?;
    Ok(())
}

/// Éteint un pad (Note Off).
fn led_off(conn: &mut MidiOutputConnection, pad: u8) -> Result<(), Box<dyn Error>> {
    conn.send(&[0x80, pad, 0x00])?;
    Ok(())
}

/// Éteint toute la grille 8×8.
fn clear_all(conn: &mut MidiOutputConnection) -> Result<(), Box<dyn Error>> {
    for row in 0..8u8 {
        for col in 0..8u8 {
            led_off(conn, row * 16 + col)?;
        }
    }
    Ok(())
}
