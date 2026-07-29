// Catalogue français. Référence historique : ces textes sont ceux de la
// première version de l'application, reprise à l'identique.
//
// Conventions de clés :
//   ui.*      éléments d'interface        action.*  types d'action (éditeur)
//   knob.*    fonctions de knob           color.*   couleurs LED
//   editor.*  panneau d'édition           toast.*   notifications
//   monitor.* onglet moniteur             midi.*    types de message MIDI
//   tray.*    menu de la zone de notification
//   result.*  retours d'action venus du backend (msg.rs)
//   error.*   erreurs, backend compris

export const fr: Record<string, string> = {
  // ===== Barre supérieure et contrôles =====
  "ui.tab.config": "Configuration",
  "ui.tab.monitor": "Moniteur",
  "ui.port": "Port",
  "ui.refresh_ports": "Rafraîchir la liste",
  "ui.connect": "Connecter",
  "ui.disconnect": "Déconnecter",
  "ui.refresh_leds": "💡 Rafraîchir LED",
  "ui.refresh_leds.title":
    "Réafficher les couleurs des pads (après un passage par le mode Set du SmartPAD)",
  "ui.status.connected": "Connecté — {port}",
  "ui.status.disconnected": "Déconnecté",
  "ui.autostart": "Démarrer avec Windows",
  "ui.autostart.title":
    "Lancer SmartPad Deck automatiquement au démarrage de Windows (réduit dans le tray)",
  "ui.learn": "🎯 Apprendre",
  "ui.learn.title": "Clique puis actionne un pad ou un knob",
  "ui.learn.waiting": "⏳ Actionne un pad/knob…",
  "ui.language.title": "Langue de l'interface",

  // ===== Deck =====
  "ui.master.title": "Master — en-tête de la colonne de scènes",
  "ui.scene.title": "Scène {n} — déclenche toute la ligne {n} de clips (mode Clip)",
  "ui.nav.up": "Bank Select — monte d'une scène (navigation Ableton/FL)",
  "ui.nav.down": "Bank Select — descend d'une scène",
  "ui.nav.left": "Bank Select — piste précédente (gauche)",
  "ui.nav.right": "Bank Select — piste suivante (droite)",
  "ui.mode.clip":
    "Clip — bascule Clip View / Track View. C'est le mode utilisé par SmartPad Deck.",
  "ui.mode.m1": "Mode 1 — Drum Rack (pads = batterie), notes sur canal 2",
  "ui.mode.m2": "Mode 2 — Séquenceur (MUTE / SOLO / RECORD), notes sur canal 3",
  "ui.mode.set": "Set — contrôleur de volume ; les LED des pads reflètent le volume",
  "ui.deck.hint":
    "Pads en mode Clip · Knobs : choisis une banque (gauche) puis clique un knob (haut). " +
    "Astuce : « 🎯 Apprendre » puis actionne un pad/knob pour le sélectionner directement.",
  "ui.bank.active": "{name} — active sur le SmartPAD",

  // ===== Knobs (infobulles de l'aiguille) =====
  "knob.value.unknown": "Valeur inconnue — tourne le knob pour la découvrir",
  "knob.value.known": "Valeur : {value} / 127 ({percent} %)",
  "knob.value.stale":
    "Mémorisée d'une session précédente — à confirmer en tournant le knob",

  // ===== Éditeur =====
  "editor.empty": "Sélectionne un pad ou un knob pour le configurer…",
  "editor.pad.title": "Pad ligne {row}, colonne {col}",
  "editor.pad.note": "(note {note})",
  "editor.knob.title": "Knob {index}",
  "editor.knob.subtitle": "({bank} · CC {cc})",
  "editor.label": "Libellé",
  "editor.label.placeholder": "Nom affiché sur le pad",
  "editor.knob.label.placeholder": "ex. Volume Teams",
  "editor.action": "Action",
  "editor.function": "Fonction",
  "editor.cc": "N° CC",
  "editor.cc.hint": "Astuce : « 🎯 Apprendre » en haut, puis tourne le knob pour capter son CC.",
  "editor.led_color": "Couleur LED",
  "editor.save": "Enregistrer",
  "editor.delete": "Supprimer",
  "editor.move": "↔ Déplacer vers…",
  "editor.copy": "⧉ Copier depuis…",
  "editor.browse": "Parcourir…",

  // Paramètres d'action
  "editor.keys": "Combinaison",
  "editor.keys.placeholder": "ex. Meta+Shift+S",
  "editor.keys.hint": "Modificateurs : Meta (Windows), Ctrl, Shift, Alt. Séparés par « + ».",
  "editor.app_exe": "Application (.exe)",
  "editor.app_exe.placeholder": "Choisis un exécutable…",
  "editor.args": "Arguments (optionnel)",
  "editor.args.placeholder": "séparés par des espaces",
  "editor.url": "URL",
  "editor.url.placeholder": "https://exemple.com",
  "editor.folder": "Dossier",
  "editor.folder.placeholder": "Choisis un dossier…",
  "editor.file": "Fichier",
  "editor.file.placeholder": "Choisis un fichier…",
  "editor.executables": "Exécutables",

  // Paramètres de knob
  "editor.knob.app": "Application (nom d'exe)",
  "editor.knob.app.placeholder": "ex. foobar2000.exe",
  "editor.knob.app.hint":
    "Lance l'app (et joue un son) pour qu'elle apparaisse dans la liste déroulante.",
  "editor.mode": "Mode",
  "editor.mode.relative": "Relatif (part du niveau actuel)",
  "editor.mode.absolute": "Absolu (position = niveau)",
  "editor.mode.scroll_relative": "Relatif (défile selon la rotation)",
  "editor.mode.scroll_absolute": "Absolu / jog (défilement continu selon la position)",
  "editor.zoom": "Zoom (Ctrl + molette) au lieu du défilement",
  "editor.jog.hint":
    "En mode jog : centre = arrêt ; plus tu tournes, plus ça défile vite, en continu (plus de limite de course).",

  // ===== Types d'action (pads) =====
  "action.none": "Aucune",
  "action.keystroke": "Raccourci clavier",
  "action.launch_app": "Lancer une application",
  "action.open_url": "Ouvrir une URL",
  "action.open_folder": "Ouvrir un dossier (Explorateur)",
  "action.open_file": "Ouvrir un fichier",
  "action.volume_up": "Volume +",
  "action.volume_down": "Volume −",
  "action.volume_mute": "Sourdine (haut-parleurs)",
  "action.mic_toggle": "Micro on/off",
  "action.media_play_pause": "Média : Lecture/Pause",
  "action.media_next": "Média : Suivant",
  "action.media_prev": "Média : Précédent",

  // Résumés affichés sur les pads de la grille
  "summary.volume_up": "Vol +",
  "summary.volume_down": "Vol −",
  "summary.volume_mute": "Mute",
  "summary.mic_toggle": "🎙️ Micro on/off",
  "summary.volume": "Volume",
  "summary.mic_volume": "🎙️ Vol micro",
  "summary.zoom": "🔍 Zoom",
  "summary.scroll": "🖱️ Défil.",
  "summary.media_play_pause": "⏯️ Play/Pause",
  "summary.media_next": "⏭️ Suivant",
  "summary.media_prev": "⏮️ Précédent",

  // ===== Fonctions de knob =====
  "knob.volume_master": "Volume général",
  "knob.app_volume": "Volume d'une application",
  "knob.mic_volume": "Volume du micro",
  "knob.scroll": "Défilement / Zoom",

  // ===== Couleurs LED =====
  "color.off": "Éteint",
  "color.rouge": "Rouge",
  "color.vert": "Vert",
  "color.bleu": "Bleu",
  "color.violet": "Violet",
  "color.cyan": "Cyan",
  "color.jaune": "Jaune",
  "color.blanc": "Blanc",

  // ===== Notifications =====
  "toast.pad_saved": "Pad enregistré",
  "toast.knob_saved": "Knob enregistré",
  "toast.dest_occupied": "Destination occupée — choisis un pad vide",
  "toast.source_empty": "Pad source vide — choisis un pad configuré",
  "toast.moved": "Config déplacée vers note {note}",
  "toast.copied": "Config copiée depuis note {note}",
  "toast.pad_learned": "Pad appris : note {note}",
  "toast.knob_learned": "Knob appris : CC {cc}",
  "toast.connect_first": "Connecte le SmartPAD d'abord",
  "toast.leds_refreshed": "LED rafraîchies",
  "toast.autostart_on": "Démarrage auto activé",
  "toast.autostart_off": "Démarrage auto désactivé",
  "toast.action": "Action",
  "pick.move": "↔ Déplacement : clique un pad VIDE (ou glisse-dépose). Échap pour annuler.",
  "pick.copy": "⧉ Copie : clique le pad SOURCE à dupliquer. Échap pour annuler.",

  // ===== Moniteur =====
  "monitor.clear": "Effacer",
  "monitor.count": "{n} message",
  "monitor.count_plural": "{n} messages",
  "monitor.col.time": "t (ms)",
  "monitor.col.raw": "Brut (hex)",
  "monitor.col.type": "Type",
  "monitor.col.channel": "Canal",
  "monitor.col.data1": "Note/CC",
  "monitor.col.data2": "Vél./Val.",
  "monitor.empty": "Connecte le port « SmartPAD » puis actionne un pad ou un knob…",

  // ===== Types de message MIDI (codes émis par midi.rs) =====
  "midi.note_on": "Note On",
  "midi.note_off": "Note Off",
  "midi.note_on_zero": "Note On=0 (=Off)",
  "midi.control_change": "Control Change",
  "midi.program_change": "Program Change",
  "midi.aftertouch_poly": "Aftertouch poly",
  "midi.aftertouch_channel": "Aftertouch canal",
  "midi.pitch_bend": "Pitch Bend",
  "midi.sysex_start": "SysEx (début)",
  "midi.sysex_end": "SysEx (fin)",
  "midi.clock": "Clock",
  "midi.start": "Start",
  "midi.continue": "Continue",
  "midi.stop": "Stop",
  "midi.active_sensing": "Active Sensing",
  "midi.reset": "Reset",
  "midi.system": "Système",
  "midi.unknown": "<inconnu>",
  "midi.empty": "<vide>",

  // ===== Menu du tray (envoyé au backend) =====
  "tray.connect": "Connecter le SmartPAD",
  "tray.disconnect": "Déconnecter le SmartPAD",
  "tray.refresh_leds": "Rafraîchir les LED",
  "tray.show": "Afficher",
  "tray.hide": "Masquer",
  "tray.quit": "Quitter",
  "tray.tooltip.connected": "SmartPad Deck — connecté ({port})",
  "tray.tooltip.asleep": "SmartPad Deck — connecté ({port}) · LED en veille",
  "tray.tooltip.disconnected": "SmartPad Deck — déconnecté",
  "tray.tooltip.error": "SmartPad Deck — {error}",

  // ===== Retours d'action (codes émis par actions.rs) =====
  "result.volume_up": "Volume +",
  "result.volume_down": "Volume −",
  "result.volume_mute": "Sourdine",
  "result.mic_muted": "Micro coupé",
  "result.mic_unmuted": "Micro activé",
  "result.volume_pct": "Volume {0} %",
  "result.app_volume_pct": "{0} {1} %",
  "result.mic_pct": "Micro {0} %",
  "result.jog": "Jog",
  "result.scroll": "Défilement",
  "result.media_play_pause": "Lecture/Pause",
  "result.media_next": "Piste suivante",
  "result.media_prev": "Piste précédente",
  "result.keystroke": "Raccourci {0}",
  "result.launched": "Lancement {0}",
  "result.opened": "Ouverture {0}",

  // ===== Erreurs =====
  "error.device_not_found": "SmartPAD introuvable — appareil branché ?",
  "error.led_not_connected": "Sortie LED non connectée.",
  "error.app_not_in_mixer": "Application « {0} » introuvable dans le mélangeur",
  "error.open_failed": "Ouverture impossible de « {0} » ({1})",
  "error.launch_failed": "Lancement impossible de « {0} » : {1}",
  "error.unknown_fkey": "Touche fonction inconnue : F{0}",
  "error.unknown_key": "Touche inconnue : « {0} »",
  "error.port_not_found": "Port MIDI introuvable.",
  "error.ports": "Erreur ports : {err}",
  "error.no_port_selected": "Aucun port sélectionné",
  "error.autostart": "Autostart indisponible : {err}",
  "error.prefix": "Erreur : {0}",
};
