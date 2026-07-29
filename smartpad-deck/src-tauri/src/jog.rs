//! Défilement « jog » : la position d'un knob règle une VITESSE de défilement
//! continue. Un thread de fond répète le défilement tant que le knob est hors
//! de sa zone centrale (contrairement au mode relatif, limité par la course du
//! potentiomètre). Sert aussi de primitive de défilement pour le mode relatif.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use enigo::{Axis, Direction, Enigo, Key, Keyboard, Mouse, Settings};

struct Jog {
    /// Vitesse signée (crans de molette par tick). 0 = arrêt.
    speed: AtomicI32,
    /// Zoom (Ctrl+molette) au lieu du défilement.
    zoom: AtomicBool,
}

static JOG: OnceLock<&'static Jog> = OnceLock::new();

/// Récupère le contrôleur (démarre le thread de fond au premier appel).
fn controller() -> &'static Jog {
    JOG.get_or_init(|| {
        let j: &'static Jog = Box::leak(Box::new(Jog {
            speed: AtomicI32::new(0),
            zoom: AtomicBool::new(false),
        }));
        thread::spawn(move || loop {
            let speed = j.speed.load(Ordering::Relaxed);
            if speed != 0 {
                let _ = do_scroll(speed, j.zoom.load(Ordering::Relaxed));
            }
            thread::sleep(Duration::from_millis(30));
        });
        j
    })
}

/// Défile de `amount` crans (négatif = vers le haut). `zoom` → Ctrl+molette.
pub fn do_scroll(amount: i32, zoom: bool) -> Result<(), String> {
    if amount == 0 {
        return Ok(());
    }
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
    if zoom {
        enigo.key(Key::Control, Direction::Press).map_err(|e| e.to_string())?;
        enigo.scroll(amount, Axis::Vertical).map_err(|e| e.to_string())?;
        enigo.key(Key::Control, Direction::Release).map_err(|e| e.to_string())?;
    } else {
        enigo.scroll(amount, Axis::Vertical).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Règle la vitesse de jog d'après la position du knob (0..127).
/// Centre (~64) = arrêt (zone morte) ; plus on s'éloigne, plus c'est rapide.
/// Au-dessus du centre → vers le haut ; en dessous → vers le bas.
pub fn set_jog(value: u8, zoom: bool) {
    let j = controller();
    let centered = value as i32 - 64;
    let speed = if centered.abs() <= 6 {
        0
    } else {
        // Montée quasi-linéaire de 1 à 12 crans selon l'écart au centre.
        let mag = ((centered.abs() - 6) / 5 + 1).clamp(1, 12);
        if centered > 0 {
            -mag // knob tourné vers le haut → défilement vers le haut
        } else {
            mag
        }
    };
    j.zoom.store(zoom, Ordering::Relaxed);
    j.speed.store(speed, Ordering::Relaxed);
}
