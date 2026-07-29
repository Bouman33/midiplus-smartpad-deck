// SmartPad Deck — backend Tauri : interception MIDI + moteur de mapping + actions + LED.

mod actions;
mod audio;
mod config;
mod engine;
mod jog;
mod led;
mod midi;
mod msg;
mod volume;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use midir::{MidiInputConnection, MidiOutputConnection};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent, Wry};
use tauri_plugin_autostart::MacosLauncher;

use config::Config;
use engine::Engine;

/// Événement émis au frontend à chaque changement d'état de la connexion MIDI.
const EVENT_CONNECTION: &str = "connection-changed";
/// Identifiant du tray et de son entrée de menu « Connecter / Déconnecter ».
const TRAY_ID: &str = "main-tray";
/// Tentatives de connexion automatique au démarrage : au boot de Windows le
/// contrôleur peut n'être énuméré que quelques secondes après l'app.
const AUTO_CONNECT_ATTEMPTS: usize = 10;
const AUTO_CONNECT_DELAY: Duration = Duration::from_secs(3);
/// Période du rafraîchissement automatique des LED (voir `spawn_led_refresh`).
const LED_REFRESH_PERIOD: Duration = Duration::from_secs(3);
/// Inactivité au bout de laquelle les LED s'éteignent (veille). Les actions
/// restent actives : le premier message reçu de l'appareil rallume tout.
/// (Pour tester rapidement, abaisser à quelques secondes.)
const LED_IDLE_TIMEOUT: Duration = Duration::from_secs(600);
/// Durée pendant laquelle un aperçu de couleur (éditeur) suspend ce rafraîchissement.
const PREVIEW_GRACE: Duration = Duration::from_secs(30);

/// État partagé de l'application.
struct AppState {
    /// Connexion MIDI d'entrée active (sa destruction ferme le port).
    conn: Mutex<Option<MidiInputConnection<()>>>,
    /// Connexion MIDI de sortie (LED) vers le SmartPAD.
    out: Mutex<Option<MidiOutputConnection>>,
    /// Moteur de mapping (config + état des knobs).
    engine: Arc<Mutex<Engine>>,
    /// Chemin du fichier de configuration JSON.
    config_path: PathBuf,
    /// Nom du port d'entrée ouvert (`None` = déconnecté). Fait aussi office
    /// d'indicateur d'état pour le tray et le frontend.
    port_name: Mutex<Option<String>>,
    /// Passe à `true` dès que l'utilisateur demande une déconnexion : les
    /// tentatives de connexion automatique du démarrage s'arrêtent alors.
    auto_connect_stopped: AtomicBool,
    /// Instant du dernier aperçu de couleur demandé par l'éditeur : le
    /// rafraîchissement périodique se met en pause pour ne pas l'écraser.
    last_preview: Mutex<Option<Instant>>,
    /// Dernière action de l'utilisateur sur le SmartPAD (pad pressé ou knob
    /// tourné), point de départ du compte à rebours de la veille.
    last_activity: Mutex<Instant>,
    /// `true` quand les LED ont été éteintes par la veille.
    leds_asleep: AtomicBool,
}

impl AppState {
    /// Applique les couleurs de la config sur l'appareil si la sortie est ouverte.
    fn refresh_leds(&self) {
        let cfg = match self.engine.lock() {
            Ok(e) => e.config.clone(),
            Err(_) => return,
        };
        if let Ok(mut guard) = self.out.lock() {
            if let Some(out) = guard.as_mut() {
                let _ = led::apply(out, &cfg);
            }
        }
    }

    /// Rallume les pads configurés sans éteindre la grille (rafraîchissement doux).
    fn relight_leds(&self) {
        let cfg = match self.engine.lock() {
            Ok(e) => e.config.clone(),
            Err(_) => return,
        };
        if let Ok(mut guard) = self.out.lock() {
            if let Some(out) = guard.as_mut() {
                let _ = led::light_configured(out, &cfg);
            }
        }
    }

    /// Éteint toute la grille (entrée en veille).
    fn clear_leds(&self) {
        if let Ok(mut guard) = self.out.lock() {
            if let Some(out) = guard.as_mut() {
                let _ = led::clear_all(out);
            }
        }
    }

    /// Repousse la veille et annule l'état endormi, sans toucher aux LED :
    /// l'appelant décide lui-même quoi réafficher.
    fn touch_activity(&self) {
        if let Ok(mut t) = self.last_activity.lock() {
            *t = Instant::now();
        }
        self.leds_asleep.store(false, Ordering::Relaxed);
    }

    /// `true` si un port d'entrée est actuellement ouvert.
    fn is_connected(&self) -> bool {
        self.port_name.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    /// `true` si l'éditeur prévisualise une couleur en ce moment.
    fn preview_active(&self) -> bool {
        self.last_preview
            .lock()
            .ok()
            .and_then(|g| *g)
            .is_some_and(|t| t.elapsed() < PREVIEW_GRACE)
    }
}

/// Libellés du menu du tray, **traduits par le frontend** et transmis via la
/// commande `set_tray_labels`.
///
/// Le backend ne connaît aucune langue : dupliquer un catalogue ici obligerait
/// à traduire deux fois chaque chaîne. Le webview, lui, possède déjà le
/// catalogue complet — il l'envoie donc au démarrage et à chaque changement de
/// langue. `{port}` et `{error}` sont substitués côté Rust, qui seul les connaît.
#[derive(Clone, serde::Deserialize)]
struct TrayLabels {
    connect: String,
    disconnect: String,
    refresh_leds: String,
    show: String,
    hide: String,
    quit: String,
    tooltip_connected: String,
    tooltip_asleep: String,
    tooltip_disconnected: String,
    tooltip_error: String,
}

impl Default for TrayLabels {
    /// Libellés utilisés tant que le webview n'a pas envoyé les siens (les
    /// toutes premières millisecondes, ou si la fenêtre ne s'ouvre jamais).
    /// En anglais, langue par défaut de l'application.
    fn default() -> Self {
        TrayLabels {
            connect: "Connect the SmartPAD".into(),
            disconnect: "Disconnect the SmartPAD".into(),
            refresh_leds: "Refresh the LEDs".into(),
            show: "Show".into(),
            hide: "Hide".into(),
            quit: "Quit".into(),
            tooltip_connected: "SmartPad Deck — connected ({port})".into(),
            tooltip_asleep: "SmartPad Deck — connected ({port}) · LEDs asleep".into(),
            tooltip_disconnected: "SmartPad Deck — disconnected".into(),
            tooltip_error: "SmartPad Deck — {error}".into(),
        }
    }
}

/// Entrées du menu du tray, conservées pour pouvoir en changer le texte.
struct TrayHandles {
    connect_item: MenuItem<Wry>,
    leds_item: MenuItem<Wry>,
    show_item: MenuItem<Wry>,
    hide_item: MenuItem<Wry>,
    quit_item: MenuItem<Wry>,
    /// Libellés courants, remplacés à chaque changement de langue.
    labels: Mutex<TrayLabels>,
}

impl TrayHandles {
    /// Copie des libellés courants (verrou relâché immédiatement).
    fn labels(&self) -> TrayLabels {
        self.labels
            .lock()
            .map(|l| l.clone())
            .unwrap_or_else(|_| TrayLabels::default())
    }
}

/// État de la connexion MIDI, renvoyé au frontend (commande + événement).
#[derive(Clone, serde::Serialize)]
struct MidiStatus {
    /// `true` si le contrôleur est connecté.
    connected: bool,
    /// Nom du port d'entrée ouvert, le cas échéant.
    port: Option<String>,
    /// Message d'erreur si la dernière tentative a échoué (sinon `None`).
    error: Option<String>,
}

// ===== Connexion / déconnexion (partagées par l'UI, le tray et le démarrage) =====

/// Ferme les ports MIDI (LED éteintes au passage) et remet l'état à « déconnecté ».
fn close_ports(state: &AppState) {
    if let Ok(mut guard) = state.out.lock() {
        if let Some(out) = guard.as_mut() {
            let _ = led::clear_all(out);
        }
        *guard = None;
    }
    if let Ok(mut guard) = state.conn.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = state.port_name.lock() {
        *guard = None;
    }
}

/// Ouvre le port MIDI d'entrée (`port_index`, ou le SmartPAD détecté si `None`)
/// puis la sortie LED. Retourne le nom du port ouvert.
fn connect_midi(app: &tauri::AppHandle, port_index: Option<usize>) -> Result<String, String> {
    let state = app.state::<AppState>();

    // Le port est EXCLUSIF sous Windows : on referme avant de rouvrir.
    close_ports(&state);

    let index = match port_index {
        Some(i) => i,
        None => midi::find_smartpad_port()?.ok_or_else(|| "error.device_not_found".to_string())?,
    };

    // Nouvelle connexion : la grille se rallume et le compte à rebours repart.
    state.touch_activity();

    let engine = Arc::clone(&state.engine);
    let (name, conn) = midi::start_listening(app.clone(), engine, index)?;
    *state.conn.lock().map_err(|e| e.to_string())? = Some(conn);
    *state.port_name.lock().map_err(|e| e.to_string())? = Some(name.clone());

    // Sortie LED : facultative, on n'échoue pas la connexion si elle manque.
    match led::open_output() {
        Ok(out) => {
            *state.out.lock().map_err(|e| e.to_string())? = Some(out);
            state.refresh_leds();
        }
        Err(e) => eprintln!("[led] sortie indisponible : {e}"),
    }

    notify_connection(app, None);
    Ok(name)
}

/// Ferme la connexion MIDI. `manual` = demandé par l'utilisateur (UI ou tray) :
/// on stoppe alors les tentatives de connexion automatique restantes.
fn disconnect_midi(app: &tauri::AppHandle, manual: bool) {
    let state = app.state::<AppState>();
    if manual {
        state.auto_connect_stopped.store(true, Ordering::Relaxed);
    }
    close_ports(&state);
    notify_connection(app, None);
}

/// Notifie le frontend et rafraîchit le tray (libellé du menu + infobulle).
fn notify_connection(app: &tauri::AppHandle, error: Option<String>) {
    let status = {
        let state = app.state::<AppState>();
        let port = state.port_name.lock().ok().and_then(|g| g.clone());
        MidiStatus {
            connected: port.is_some(),
            port,
            error,
        }
    };

    if let Some(handles) = app.try_state::<TrayHandles>() {
        let labels = handles.labels();
        let _ = handles.connect_item.set_text(if status.connected {
            &labels.disconnect
        } else {
            &labels.connect
        });
    }
    set_tray_tooltip(app, status.error.as_deref());

    let _ = app.emit(EVENT_CONNECTION, status);
}

/// Met l'infobulle du tray au diapason : port connecté, veille des LED, ou erreur.
fn set_tray_tooltip(app: &tauri::AppHandle, error: Option<&str>) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let labels = app
        .try_state::<TrayHandles>()
        .map(|h| h.labels())
        .unwrap_or_default();
    let state = app.state::<AppState>();
    let port = state.port_name.lock().ok().and_then(|g| g.clone());
    let tooltip = match (error, port) {
        (Some(err), _) => labels.tooltip_error.replace("{error}", err),
        (None, Some(port)) if state.leds_asleep.load(Ordering::Relaxed) => {
            labels.tooltip_asleep.replace("{port}", &port)
        }
        (None, Some(port)) => labels.tooltip_connected.replace("{port}", &port),
        (None, None) => labels.tooltip_disconnected.clone(),
    };
    let _ = tray.set_tooltip(Some(tooltip));
}

/// Bascule connexion/déconnexion depuis le tray. Le travail se fait dans un
/// thread : on est ici dans le gestionnaire d'événements de menu, et modifier
/// le menu depuis ce contexte passe par la boucle principale.
fn toggle_connection_from_tray(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if app.state::<AppState>().is_connected() {
            disconnect_midi(&app, true);
        } else {
            // Une connexion manuelle réactive aussi la connexion automatique.
            app.state::<AppState>()
                .auto_connect_stopped
                .store(false, Ordering::Relaxed);
            if let Err(e) = connect_midi(&app, None) {
                eprintln!("[midi] connexion depuis le tray impossible : {e}");
                notify_connection(&app, Some(e));
            }
        }
    });
}

/// Signale une activité de l'utilisateur sur le SmartPAD (tout message MIDI
/// reçu : pad pressé ou relâché, knob tourné…). Repousse la veille et, si les
/// LED étaient éteintes, les rallume.
///
/// Appelé depuis le thread MIDI : le rallumage part dans un thread à part pour
/// ne pas retarder le traitement des messages suivants.
pub(crate) fn on_device_activity(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    if let Ok(mut t) = state.last_activity.lock() {
        *t = Instant::now();
    }
    // `swap` garantit qu'un seul message déclenche le réveil.
    if state.leds_asleep.swap(false, Ordering::Relaxed) {
        let app = app.clone();
        std::thread::spawn(move || {
            app.state::<AppState>().relight_leds();
            set_tray_tooltip(&app, None);
        });
    }
}

/// Réaffiche périodiquement les couleurs des pads.
///
/// Le SmartPAD éteint toute la grille quand on passe en mode **Set** (les pads
/// y affichent le niveau des knobs) et ne la restaure pas au retour en **Clip**.
/// Aucun message MIDI ne signale ce changement de mode — les boutons Clip/Set
/// n'émettent rien — d'où ce réaffichage en boucle. Il n'envoie que les
/// allumages des pads configurés, sans extinction préalable : invisible quand
/// l'affichage est déjà correct, et sans effet en mode Set (l'appareil ignore
/// alors le MIDI entrant).
fn spawn_led_refresh(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(LED_REFRESH_PERIOD);
        let state = app.state::<AppState>();
        if !state.is_connected() || state.preview_active() {
            continue;
        }
        let idle = state
            .last_activity
            .lock()
            .map(|t| t.elapsed())
            .unwrap_or_default();
        if idle >= LED_IDLE_TIMEOUT {
            // Veille : on éteint une seule fois, puis on laisse la grille noire.
            if !state.leds_asleep.swap(true, Ordering::Relaxed) {
                state.clear_leds();
                set_tray_tooltip(&app, None);
            }
        } else if !state.leds_asleep.load(Ordering::Relaxed) {
            state.relight_leds();
        }
    });
}

/// Connecte le SmartPAD au démarrage, avec quelques essais espacés tant que
/// l'appareil n'est pas encore visible (branchement/boot Windows).
fn spawn_auto_connect(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        for attempt in 0..AUTO_CONNECT_ATTEMPTS {
            if attempt > 0 {
                std::thread::sleep(AUTO_CONNECT_DELAY);
            }
            {
                let state = app.state::<AppState>();
                // L'utilisateur a pris la main entre-temps : on n'insiste pas.
                if state.auto_connect_stopped.load(Ordering::Relaxed) || state.is_connected() {
                    return;
                }
            }
            match connect_midi(&app, None) {
                Ok(name) => {
                    println!("[midi] connexion automatique : {name}");
                    return;
                }
                Err(e) if attempt + 1 == AUTO_CONNECT_ATTEMPTS => {
                    eprintln!("[midi] connexion automatique abandonnée : {e}");
                }
                Err(_) => {}
            }
        }
    });
}

// ===== Commandes exposées au frontend =====

/// Liste les ports d'entrée MIDI disponibles (index = position dans la liste).
#[tauri::command]
fn list_midi_ports() -> Result<Vec<String>, String> {
    midi::list_ports()
}

/// Démarre l'écoute sur le port `portIndex`. Retourne le nom du port ouvert.
#[tauri::command]
fn start_midi(app: tauri::AppHandle, port_index: usize) -> Result<String, String> {
    app.state::<AppState>()
        .auto_connect_stopped
        .store(false, Ordering::Relaxed);
    connect_midi(&app, Some(port_index))
}

/// Arrête l'écoute MIDI et éteint les LED.
#[tauri::command]
fn stop_midi(app: tauri::AppHandle) -> Result<(), String> {
    disconnect_midi(&app, true);
    Ok(())
}

/// État courant de la connexion (le tray ou le démarrage peuvent l'avoir ouverte).
#[tauri::command]
fn midi_status(state: tauri::State<'_, AppState>) -> MidiStatus {
    let port = state.port_name.lock().ok().and_then(|g| g.clone());
    MidiStatus {
        connected: port.is_some(),
        port,
        error: None,
    }
}

/// Renvoie la configuration courante (liste des bindings).
#[tauri::command]
fn get_config(state: tauri::State<'_, AppState>) -> Result<Config, String> {
    Ok(state.engine.lock().map_err(|e| e.to_string())?.config.clone())
}

/// Enregistre une nouvelle configuration (persistée, appliquée à chaud, LED mises à jour).
#[tauri::command]
fn save_config(state: tauri::State<'_, AppState>, config: Config) -> Result<(), String> {
    config.save(&state.config_path)?;
    state.engine.lock().map_err(|e| e.to_string())?.config = config;
    state.touch_activity(); // voir sa config s'appliquer prime sur la veille
    state.refresh_leds();
    Ok(())
}

/// Réapplique les couleurs LED de la config sur l'appareil.
#[tauri::command]
fn apply_leds(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.touch_activity(); // un rafraîchissement demandé sort de veille
    state.refresh_leds();
    Ok(())
}

/// Liste les applications actuellement dans le mélangeur de volume (noms d'exe).
#[tauri::command]
fn list_audio_sessions() -> Result<Vec<String>, String> {
    audio::list_audio_sessions()
}

/// Prévisualise en direct la couleur d'un pad (sans toucher la config).
#[tauri::command]
fn set_led(state: tauri::State<'_, AppState>, pad: u8, color: String) -> Result<(), String> {
    // Met en pause le rafraîchissement périodique, qui écraserait l'aperçu.
    if let Ok(mut guard) = state.last_preview.lock() {
        *guard = Some(Instant::now());
    }
    state.touch_activity(); // on édite les couleurs : pas de veille en plein travail
    if let Ok(mut guard) = state.out.lock() {
        if let Some(out) = guard.as_mut() {
            return led::set_one(out, pad, &color);
        }
    }
    Err("error.led_not_connected".into())
}

/// Reçoit du frontend les libellés du menu du tray, déjà traduits, et les
/// applique. Appelée au démarrage puis à chaque changement de langue.
#[tauri::command]
fn set_tray_labels(app: tauri::AppHandle, labels: TrayLabels) -> Result<(), String> {
    let Some(handles) = app.try_state::<TrayHandles>() else {
        return Ok(()); // tray pas encore construit : rien à mettre à jour
    };
    if let Ok(mut guard) = handles.labels.lock() {
        *guard = labels.clone();
    }
    let connected = app.state::<AppState>().is_connected();
    let _ = handles.connect_item.set_text(if connected {
        &labels.disconnect
    } else {
        &labels.connect
    });
    let _ = handles.leds_item.set_text(&labels.refresh_leds);
    let _ = handles.show_item.set_text(&labels.show);
    let _ = handles.hide_item.set_text(&labels.hide);
    let _ = handles.quit_item.set_text(&labels.quit);
    set_tray_tooltip(&app, None);
    Ok(())
}

/// Affiche et met au premier plan la fenêtre principale.
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        // Autostart Windows : relance l'exe au démarrage avec l'argument
        // "--minimized" pour qu'il démarre directement réduit dans le tray.
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let config_path = config_dir.join("config.json");
            let config = Config::load_or_seed(&config_path);
            println!(
                "[config] {} binding(s) chargé(s) depuis {}",
                config.bindings.len(),
                config_path.display()
            );
            app.manage(AppState {
                conn: Mutex::new(None),
                out: Mutex::new(None),
                engine: Arc::new(Mutex::new(Engine::new(config))),
                config_path,
                port_name: Mutex::new(None),
                auto_connect_stopped: AtomicBool::new(false),
                last_preview: Mutex::new(None),
                last_activity: Mutex::new(Instant::now()),
                leds_asleep: AtomicBool::new(false),
            });

            // --- Icône dans le tray + menu ---
            // Libellés anglais par défaut : le webview enverra les siens,
            // traduits, dès qu'il aura chargé (commande `set_tray_labels`).
            let defaults = TrayLabels::default();
            let connect_i =
                MenuItem::with_id(app, "toggle-connect", &defaults.connect, true, None::<&str>)?;
            let leds_i = MenuItem::with_id(
                app,
                "refresh-leds",
                &defaults.refresh_leds,
                true,
                None::<&str>,
            )?;
            let show_i = MenuItem::with_id(app, "show", &defaults.show, true, None::<&str>)?;
            let hide_i = MenuItem::with_id(app, "hide", &defaults.hide, true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", &defaults.quit, true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(
                app,
                &[&connect_i, &leds_i, &sep, &show_i, &hide_i, &sep, &quit_i],
            )?;
            // Conservés pour pouvoir changer les libellés (état, langue).
            app.manage(TrayHandles {
                connect_item: connect_i,
                leds_item: leds_i,
                show_item: show_i,
                hide_item: hide_i,
                quit_item: quit_i,
                labels: Mutex::new(defaults.clone()),
            });

            TrayIconBuilder::with_id(TRAY_ID)
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip(&defaults.tooltip_disconnected)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "toggle-connect" => toggle_connection_from_tray(app),
                    "refresh-leds" => {
                        // Hors du gestionnaire d'événements : l'envoi des 64+
                        // messages MIDI ne doit pas bloquer la boucle d'UI.
                        let app = app.clone();
                        std::thread::spawn(move || app.state::<AppState>().refresh_leds());
                    }
                    "show" => show_main_window(app),
                    "hide" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.hide();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    // Clic gauche sur l'icône → réafficher la fenêtre.
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;

            // --- Fermeture de la fenêtre → masquer (l'app reste active en fond) ---
            if let Some(window) = app.get_webview_window("main") {
                let win = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = win.hide();
                    }
                });

                // Démarrage réduit (autostart) : on masque la fenêtre au boot.
                if std::env::args().any(|a| a == "--minimized") {
                    let _ = window.hide();
                }
            }

            // --- Connexion automatique si le SmartPAD est branché ---
            spawn_auto_connect(app.handle().clone());
            // --- Réaffichage périodique des LED (retour du mode Set) ---
            spawn_led_refresh(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_midi_ports,
            start_midi,
            stop_midi,
            midi_status,
            get_config,
            save_config,
            apply_leds,
            set_led,
            set_tray_labels,
            list_audio_sessions
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
