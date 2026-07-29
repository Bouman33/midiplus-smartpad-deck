//! Moteur de mapping : confronte chaque message MIDI entrant aux bindings de la
//! config et renvoie les actions à exécuter.

use std::collections::HashMap;

use crate::config::{Action, Config, MatchKind};

/// Une action déclenchée par un message, prête à être exécutée.
pub struct Fired {
    pub label: String,
    pub action: Action,
    /// Valeur brute du message (vélocité pour un pad, valeur du CC pour un knob).
    pub value: u8,
    /// Variation de valeur (CC) depuis le dernier message : sens et amplitude de
    /// rotation d'un knob. Toujours 0 pour les pads (Note On).
    pub delta: i32,
}

/// Moteur : détient la config active et l'état des knobs.
pub struct Engine {
    pub config: Config,
    /// Dernière valeur vue par (canal, cc), pour calculer la variation (delta).
    last_cc: HashMap<(u8, u8), u8>,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            last_cc: HashMap::new(),
        }
    }

    /// Analyse un message MIDI brut et renvoie les bindings qui correspondent.
    pub fn process(&mut self, msg: &[u8]) -> Vec<Fired> {
        if msg.len() < 2 {
            return Vec::new();
        }
        let status = msg[0];
        let high = status & 0xF0;
        let channel = (status & 0x0F) + 1; // 1..16
        let number = msg[1];
        let value = msg.get(2).copied().unwrap_or(0);

        // On ne déclenche que sur appui de pad (Note On vel>0) et sur CC.
        let (kind, delta) = match high {
            0x90 if value > 0 => (MatchKind::NoteOn, 0),
            0xB0 => {
                // Premier message d'un knob : delta 0 (il prend la main depuis
                // le volume Windows actuel), puis variation réelle ensuite.
                let prev = self.last_cc.insert((channel, number), value);
                let delta = value as i32 - prev.unwrap_or(value) as i32;
                (MatchKind::ControlChange, delta)
            }
            _ => return Vec::new(),
        };

        self.config
            .bindings
            .iter()
            .filter(|b| b.enabled)
            .filter(|b| {
                b.matcher.kind == kind
                    && b.matcher.number == number
                    && b.matcher.channel.map_or(true, |c| c == channel)
            })
            .map(|b| Fired {
                label: b.label.clone(),
                action: b.action.clone(),
                value,
                delta,
            })
            .collect()
    }
}
