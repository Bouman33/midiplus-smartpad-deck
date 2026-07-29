//! midi-probe — Test d'interception MIDI pour le Midiplus SmartPAD.
//!
//! Liste les ports d'entrée MIDI, se connecte au SmartPAD (ou au port choisi),
//! affiche chaque message reçu (brut + décodé), puis, après la fenêtre d'écoute,
//! imprime un RÉCAPITULATIF des codes uniques (pratique pour bâtir la table
//! pad/knob -> code MIDI).
//!
//! ⚠️ Sous Windows, un port MIDI d'entrée est EXCLUSIF : fermer Bome MIDI
//! Translator (ou tout autre logiciel qui écoute le SmartPAD) avant de lancer.
//!
//! Usage :
//!   cargo run                 -> écoute 60 s sur le port "SmartPAD"
//!   cargo run -- 30           -> écoute 30 s
//!   cargo run -- 30 2         -> écoute 30 s sur le port d'index 2

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use midir::{Ignore, MidiInput};

fn main() {
    if let Err(err) = run() {
        eprintln!("\n[ERREUR] {}", err);
        eprintln!("Astuce : vérifie que Bome MIDI Translator (ou autre) est bien FERMÉ,");
        eprintln!("         car le port MIDI d'entrée est exclusif sous Windows.");
        std::process::exit(1);
    }
}

/// Clé d'agrégation d'un message pour le récapitulatif : (statut, data1).
/// On ignore data2 (vélocité/valeur) qui varie à chaque appui/rotation.
type SummaryKey = (u8, Option<u8>);

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let secs: u64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(60);
    let forced_index: Option<usize> = args.next().and_then(|a| a.parse().ok());

    let mut midi_in = MidiInput::new("midi-probe")?;
    midi_in.ignore(Ignore::None);

    let ports = midi_in.ports();
    if ports.is_empty() {
        return Err("Aucun port d'entrée MIDI détecté.".into());
    }

    println!("=== Ports d'entrée MIDI détectés ===");
    for (i, p) in ports.iter().enumerate() {
        let name = midi_in.port_name(p).unwrap_or_else(|_| "<inconnu>".into());
        println!("  [{}] {}", i, name);
    }
    println!();

    let chosen = match forced_index {
        Some(i) if i < ports.len() => i,
        Some(i) => return Err(format!("Index de port invalide : {}", i).into()),
        None => ports
            .iter()
            .position(|p| {
                midi_in
                    .port_name(p)
                    .map(|n| n.to_lowercase().contains("smartpad"))
                    .unwrap_or(false)
            })
            .unwrap_or(0),
    };

    let port = &ports[chosen];
    let port_name = midi_in.port_name(port)?;
    println!("Connexion au port [{}] : {}", chosen, port_name);
    println!("Écoute pendant {} s — actionne TOUS les pads et tourne TOUS les knobs !", secs);
    println!();
    println!("{:>10}  {:<14}  {:<28}  {}", "t(ms)", "brut (hex)", "type", "détail");
    println!("{}", "-".repeat(78));

    // Accumulateur partagé pour le récapitulatif de fin.
    let summary: Arc<Mutex<BTreeMap<SummaryKey, (String, u32)>>> =
        Arc::new(Mutex::new(BTreeMap::new()));
    let summary_cb = Arc::clone(&summary);

    let _conn = midi_in.connect(
        port,
        "midi-probe-in",
        move |stamp, message, _| {
            let ms = stamp / 1000; // midir donne des microsecondes
            let hex = message
                .iter()
                .map(|b| format!("{:02X}", b))
                .collect::<Vec<_>>()
                .join(" ");
            let (kind, detail) = decode(message);
            println!("{:>10}  {:<14}  {:<28}  {}", ms, hex, kind, detail);

            if !message.is_empty() {
                let key: SummaryKey = (message[0], message.get(1).copied());
                let mut map = summary_cb.lock().unwrap();
                let entry = map.entry(key).or_insert_with(|| (kind.clone(), 0));
                entry.1 += 1;
            }
        },
        (),
    )?;

    thread::sleep(Duration::from_secs(secs));

    // Le drop de _conn ferme la connexion proprement.
    drop(_conn);

    println!();
    println!("=== RÉCAPITULATIF — codes uniques captés (data2 ignoré) ===");
    let map = summary.lock().unwrap();
    if map.is_empty() {
        println!("(aucun message reçu — pense à fermer Bome et à actionner le SmartPAD)");
    } else {
        println!("{:<12}  {:<28}  {}", "statut+d1", "type", "occurrences");
        println!("{}", "-".repeat(60));
        for ((status, d1), (kind, count)) in map.iter() {
            let key_hex = match d1 {
                Some(v) => format!("{:02X} {:02X}", status, v),
                None => format!("{:02X}", status),
            };
            println!("{:<12}  {:<28}  {}", key_hex, kind, count);
        }
    }

    Ok(())
}

/// Décode un message MIDI canal/système en (type, détail lisible).
fn decode(msg: &[u8]) -> (String, String) {
    if msg.is_empty() {
        return ("<vide>".into(), String::new());
    }
    let status = msg[0];
    let d1 = msg.get(1).copied();
    let d2 = msg.get(2).copied();

    if status >= 0xF0 {
        let name = match status {
            0xF0 => "SysEx (début)",
            0xF7 => "SysEx (fin)",
            0xF8 => "Clock",
            0xFA => "Start",
            0xFB => "Continue",
            0xFC => "Stop",
            0xFE => "Active Sensing",
            0xFF => "Reset",
            _ => "Système",
        };
        return (name.to_string(), String::new());
    }

    let channel = (status & 0x0F) + 1;
    let high = status & 0xF0;
    match high {
        0x80 => (
            format!("Note Off  (ch{})", channel),
            format!("note={} velocité={}", d1.unwrap_or(0), d2.unwrap_or(0)),
        ),
        0x90 => {
            let vel = d2.unwrap_or(0);
            let label = if vel == 0 { "Note On=0 (=Off)" } else { "Note On" };
            (
                format!("{} (ch{})", label, channel),
                format!("note={} velocité={}", d1.unwrap_or(0), vel),
            )
        }
        0xA0 => (
            format!("Aftertouch poly (ch{})", channel),
            format!("note={} pression={}", d1.unwrap_or(0), d2.unwrap_or(0)),
        ),
        0xB0 => (
            format!("Control Change (ch{})", channel),
            format!("cc={} valeur={}", d1.unwrap_or(0), d2.unwrap_or(0)),
        ),
        0xC0 => (
            format!("Program Change (ch{})", channel),
            format!("program={}", d1.unwrap_or(0)),
        ),
        0xD0 => (
            format!("Aftertouch canal (ch{})", channel),
            format!("pression={}", d1.unwrap_or(0)),
        ),
        0xE0 => {
            let bend = (((d2.unwrap_or(0) as i32) << 7) | d1.unwrap_or(0) as i32) - 8192;
            (format!("Pitch Bend (ch{})", channel), format!("valeur={}", bend))
        }
        _ => ("<inconnu>".into(), String::new()),
    }
}
