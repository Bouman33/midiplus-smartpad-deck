//! Modèle de configuration : la liste des *bindings* MIDI → action, avec
//! persistance JSON. Le moteur (voir `engine.rs`) consomme cette config.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Type de message MIDI sur lequel un binding se déclenche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    /// Appui sur un pad (Note On avec vélocité > 0).
    NoteOn,
    /// Rotation / bouton d'un contrôle continu (Control Change).
    ControlChange,
}

/// Critère de correspondance sur un message MIDI entrant.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MidiMatcher {
    pub kind: MatchKind,
    /// Canal 1..16. `None` = n'importe quel canal (utile car le SmartPAD
    /// change de canal selon le bank actif).
    #[serde(default)]
    pub channel: Option<u8>,
    /// Numéro de note (pads) ou numéro de CC (knobs).
    pub number: u8,
}

/// Action déclenchée lorsqu'un binding correspond.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// Envoie une combinaison de touches. Ex. `["Meta","Shift","s"]` = Win+Shift+S.
    /// Les modificateurs (Meta/Ctrl/Shift/Alt) sont maintenus enfoncés pendant
    /// la dernière touche « principale ».
    Keystroke { keys: Vec<String> },
    /// Lance un exécutable (avec arguments optionnels).
    LaunchApp {
        path: String,
        #[serde(default)]
        args: Vec<String>,
    },
    /// Ouvre une URL dans le navigateur par défaut.
    OpenUrl { url: String },
    /// Ouvre un dossier dans l'Explorateur Windows.
    OpenFolder { path: String },
    /// Ouvre un fichier avec son application par défaut.
    OpenFile { path: String },
    /// Monte le volume système d'un cran (touche média).
    VolumeUp,
    /// Baisse le volume système d'un cran.
    VolumeDown,
    /// Coupe / rétablit le son.
    VolumeMute,
    /// Coupe / réactive le microphone (bascule mute du périphérique d'entrée).
    MicToggle,
    /// Knob relatif : monte/baisse selon le sens de rotation (variation du CC).
    VolumeKnob,
    /// Knob absolu : la valeur du CC (0..127) règle le volume maître (0..100 %).
    VolumeSet,
    /// Knob → volume d'une application précise du mélangeur (par nom d'exe).
    AppVolume {
        app: String,
        #[serde(default)]
        absolute: bool,
    },
    /// Knob → volume du microphone (périphérique de capture par défaut).
    MicVolume {
        #[serde(default)]
        absolute: bool,
    },
    /// Knob → défilement (molette). `zoom` = true → Ctrl+molette (zoom).
    /// `absolute` = true → mode « jog » : la position règle une vitesse continue.
    Scroll {
        #[serde(default)]
        zoom: bool,
        #[serde(default)]
        absolute: bool,
    },
    /// Touches média.
    MediaPlayPause,
    MediaNext,
    MediaPrev,
}

/// Un binding = un critère MIDI associé à une action, avec un libellé.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Binding {
    #[serde(default)]
    pub label: String,
    pub matcher: MidiMatcher,
    pub action: Action,
    /// Couleur LED du pad (nom : rouge/vert/bleu/violet/cyan/jaune/blanc).
    /// `None` = pad éteint. Voir `led::color_velocity`.
    #[serde(default)]
    pub color: Option<String>,
    /// Permet de désactiver un binding sans le supprimer.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Configuration complète, persistée en JSON.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Config {
    #[serde(default)]
    pub bindings: Vec<Binding>,
}

impl Config {
    /// Config d'exemple pour valider le moteur (étape 3) : reprend le preset
    /// Bome d'origine (pad note 7, tout canal) → capture d'écran Win+Shift+S.
    pub fn seed() -> Self {
        Config {
            bindings: vec![Binding {
                // Libellé neutre : c'est une donnée utilisateur, jamais
                // traduite ensuite. Le laisser dans une langue donnée
                // l'imposerait à tous les nouveaux utilisateurs.
                label: "Win+Shift+S".into(),
                matcher: MidiMatcher {
                    kind: MatchKind::NoteOn,
                    channel: None,
                    number: 7,
                },
                action: Action::Keystroke {
                    keys: vec!["Meta".into(), "Shift".into(), "s".into()],
                },
                color: Some("rouge".into()),
                enabled: true,
            }],
        }
    }

    /// Charge la config depuis `path`. Si le fichier n'existe pas, écrit et
    /// renvoie la config d'exemple.
    pub fn load_or_seed(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|err| {
                eprintln!("[config] JSON invalide ({err}), config d'exemple utilisée.");
                Config::seed()
            }),
            Err(_) => {
                let seed = Config::seed();
                let _ = seed.save(path);
                seed
            }
        }
    }

    /// Écrit la config en JSON (crée le dossier parent si besoin).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }
}
