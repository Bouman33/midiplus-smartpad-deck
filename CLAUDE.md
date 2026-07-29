# SmartPad Deck — Contrôleur MIDI → actions Windows (« Streamdeck maison »)

## Objectif
Transformer le contrôleur MIDI **Midiplus SmartPAD** (grille 8×8 + 8 knobs + boutons)
en équivalent Stream Deck : mapper pads et knobs sur des actions Windows (raccourcis
clavier, lancement d'app, ouverture URL/fichier/dossier, volume, média…), avec **feedback
LED couleur** sur les pads. Remplace « Bome MIDI Translator » (interface jugée peu pratique).

## Stack
- **Rust + Tauri v2** : moteur natif Rust, UI web (vanilla TS + Vite) dans une fenêtre native
  avec **icône dans le tray**. Binaire léger, un seul `.exe`.
- Environnement : Rust 1.95, Node 24, WebView2 présent. Windows 11.

## Projet public (depuis le 29/07/2026)
- Dépôt : **https://github.com/Bouman33/midiplus-smartpad-deck**, public, licence **GPL-3.0-only**.
- Identité git **locale au dépôt** (`180268323+Bouman33@users.noreply.github.com`) — la config
  git globale de la machine est volontairement vide, ne pas la remplir.
- **Public = anglais, interne = français.** `README.md` et `docs/hardware.md` sont en anglais
  (c'est ce que lira la communauté) ; `CLAUDE.md` et `docs/knobs-mode-relatif.md` restent en
  français comme notes de développement. Garder cette séparation en ajoutant de la doc.

## Internationalisation (depuis le 29/07/2026)
- **Un seul catalogue, côté frontend** : `smartpad-deck/src/locales/{en,fr}.ts` (191 clés),
  moteur maison dans `src/i18n.ts` (pas de dépendance). Langue par défaut = **anglais**, avec
  détection `navigator.language` et choix mémorisé dans le localStorage (`smartpad.locale`).
- ⚠️ **Le backend Rust n'écrit plus aucune phrase.** Il renvoie des **codes** (`msg.rs`,
  type `Msg { code, params }`) que le frontend traduit. En ajoutant une action ou une erreur
  visible, renvoyer un code et l'ajouter **aux deux** catalogues — jamais un texte en dur.
- ⚠️ **`MidiEvent.kind` est un code stable** (`note_on`, `control_change`…), pas un libellé.
  La logique du frontend s'appuie dessus : ne pas le traduire côté Rust.
- **Le menu du tray est construit en Rust mais traduit par le webview** : `main.ts` envoie les
  libellés via la commande `set_tray_labels` au démarrage et à chaque changement de langue.
  `{port}` et `{error}` sont substitués côté Rust. Les libellés par défaut de `TrayLabels`
  (anglais) ne servent que le temps du chargement du webview.
- Les **libellés saisis par l'utilisateur** (noms de pads/knobs dans `config.json`) sont des
  **données** : jamais traduits.
- Contrôle de cohérence : comparer les clés de `fr.ts` et `en.ts` (parité stricte) après toute
  modification ; `t()` renvoie la clé telle quelle si elle manque, ce qui rend l'oubli visible
  et laisse passer les erreurs système sans code i18n.
- **CI** : `.github/workflows/build.yml` (app + probes sur `windows-latest`) à chaque push, et
  `release.yml` qui publie l'installeur NSIS en release **brouillon** sur un tag `v*`.
  → Toute évolution du build local doit être répercutée dans ces workflows.
- ⚠️ **Ne jamais versionner** `target/`, `node_modules/`, `dist/`, `src-tauri/gen/schemas/`,
  `.claude/` : ~13,5 Go, couverts par le `.gitignore` racine. `midi-probe/capture.log` est en
  revanche **volontairement versionné** (preuve des specs matériel).
- ⚠️ **Photos du matériel** : les fichiers `IMG*.jpg` sont gitignorés car les originaux
  contiennent des **métadonnées EXIF (GPS, modèle du téléphone)**. Seule une copie réencodée
  sans EXIF va dans `docs/images/`.

## Structure du dépôt
```
smartpad/
├── CLAUDE.md            # ce fichier (notes de dev, français)
├── README.md            # vitrine publique (anglais)
├── LICENSE              # GPL-3.0
├── .github/             # CI build + release, template d'issue
├── docs/
│   ├── hardware.md            # specs MIDI rétro-ingéniées (anglais, public)
│   ├── images/                # illustrations du README (sans EXIF)
│   └── knobs-mode-relatif.md  # limite du mode relatif (course finie des potards) + pistes
├── midi-probe/          # outil de test isolé : capture MIDI IN (cargo run -- <secondes>)
├── led-probe/           # outil de test isolé : test LED / MIDI OUT (cargo run -- <maintien_s>)
│   └── (voir aussi midi-probe/capture.log : trace de capture matérielle)
└── smartpad-deck/       # l'application Tauri
    ├── index.html       # structure UI (deck, éditeur, moniteur)
    ├── src/
    │   ├── main.ts      # TOUTE la logique frontend (grille, knobs, banques, éditeur,
    │   │                #   apprentissage, déplacer/copier, moniteur, connexion, autostart)
    │   └── styles.css   # thème sombre + deck façon SmartPAD
    └── src-tauri/
        ├── tauri.conf.json   # fenêtre 1400×1100, bundle NSIS, identifier com.smartpaddeck.app
        ├── capabilities/default.json  # permissions (core, opener, dialog, autostart)
        └── src/
            ├── lib.rs    # setup Tauri, commandes, état (AppState), tray, close→tray, autostart
            ├── midi.rs   # écoute MIDI IN (midir), émet events "midi-message" + "action-fired"
            ├── engine.rs # moteur de mapping : match (canal+type+note/cc), calcule le delta knob
            ├── config.rs # modèle serde (Binding, MidiMatcher, Action) + persistance JSON
            ├── actions.rs# exécuteur d'actions (enigo clavier/scroll, open, volume, média…)
            ├── led.rs     # feedback LED (MIDI OUT vers le SmartPAD)
            ├── volume.rs  # volume système + micro (Core Audio / WASAPI, cache thread-local)
            ├── audio.rs   # volume par application (sessions audio + nom d'exe)
            └── jog.rs     # défilement continu « jog » (thread de fond) + primitive scroll
```

## Matériel SmartPAD — specs confirmées (manuel + capture)
- **Pads → Note On (`9n`) / Note Off (`8n`)**, le **canal dépend du MODE actif** :
  - **Clip** : `90 XX 7F` (canal 1), note `0x00`–`0x77` — **mode utilisé par l'app** (grille 8×8).
  - **Mode1** : `91` (canal 2), `0x14`–`0x53` · **Mode2** : `92` (canal 3), `0x20`–`0x47`.
  - En mode Clip : **note = ligne*16 + colonne** ; l'adresse LED d'un pad = sa note.
- **Knobs → Control Change canal 1**. Ce sont des **potentiomètres absolus** (0→127).
  CC = **banque × 16 + index_knob** (banques colonne gauche, ordre : Volume=0, SendA=1,
  SendB=2, Pan=3, Control1=4…Control4=7). Ex. Volume→CC 0-7, SendA→16-23, SendB→32-39.
- **LED (MIDI OUT vers l'appareil)** : allumer `90 <padID> <couleur>`, éteindre `80 <padID> 00`.
  padID = ligne*16 + colonne. Vélocité = couleur : `7F`rouge `60`vert `50`bleu `40`violet
  `30`cyan `20`jaune `10`blanc `00`éteint. **Il faut éteindre avant de changer de couleur.**
- Les **boutons de banque (gauche) n'émettent AUCUN MIDI** : la banque active est **déduite du
  CC** d'un knob qu'on tourne (affichée en vert dans l'app ; sélection app = anneau bleu).
- ⚠️ **Port MIDI d'entrée EXCLUSIF sous Windows** : fermer Bome MIDI Translator pour que
  `midir` ouvre le port « SmartPAD ».

## Fonctionnalités implémentées
- **Pads** : raccourci clavier (enigo, `Meta`=Windows), lancer app (+ Parcourir…), ouvrir
  URL/dossier/fichier (ShellExecuteW), volume +/−/mute, **micro on/off**, touches média.
- **Knobs** : volume général, **volume par application** (dropdown des apps du mélangeur),
  volume micro, **défilement/zoom** — chacun en mode **relatif** ou **absolu/jog**.
- **UI** : deck façon SmartPAD (8 knobs en haut, 8 banques à gauche, grille 8×8, colonne de
  scènes + rangée de modes en référence avec infobulles), éditeur pad ET knob, **apprentissage
  global** (🎯 puis actionner un pad/knob), **déplacer** (glisser-déposer ou bouton, vers pad
  vide) / **copier** un pad, **feedback LED couleur** (aperçu live + à l'enregistrement).
- **Aiguille des knobs** : chaque cadran s'oriente selon la dernière valeur CC reçue
  (0 → −135°, 64 → haut, 127 → +135°, via `--knob-angle`). La position n'est connue **qu'après
  une rotation** (le SmartPAD n'émet rien spontanément), d'où 3 états : inconnue (aiguille
  neutre, opacité 0.3), **mémorisée** d'une session précédente (`knob--stale`, opacité 0.6) et
  confirmée (pleine). Valeurs persistées par CC dans le **localStorage** du webview
  (`smartpad.knobValues`, écriture différée d'1 s) — **pas** dans `config.json`.
- **LED** : bouton **💡 Rafraîchir LED** dans l'app + entrée **Rafraîchir les LED** dans le tray,
  et surtout **réaffichage périodique automatique** (`spawn_led_refresh`, toutes les 3 s) : le
  SmartPAD éteint toute la grille en mode **Set** et ne la restaure pas au retour en **Clip**.
  N'envoie que les **allumages des pads configurés** (`led::light_configured`, sans `clear_all`)
  → invisible si l'affichage est déjà bon, et **sans effet en mode Set** (l'appareil y ignore le
  MIDI entrant, vérifié sur le matériel). Suspendu 30 s après un aperçu de couleur de l'éditeur
  (`set_led`), sinon l'aperçu serait écrasé.
- **Veille des LED** : après `LED_IDLE_TIMEOUT` sans **aucun message MIDI** reçu, la grille
  s'éteint (`clear_all`) — les **actions restent actives**. Le premier message venu de
  l'appareil (pad, knob…) rallume tout via `on_device_activity`, appelé depuis le callback MIDI.
  Sortent aussi de veille : connexion, `apply_leds`, `save_config`, aperçu `set_led`.
  L'infobulle du tray affiche « · LED en veille ». `LED_IDLE_TIMEOUT` = **600 s** (10 min) ;
  l'abaisser à quelques secondes pour tester. Sans risque de blocage : l'appareil n'émet rien au repos
  (aucun Clock ni Active Sensing dans `midi-probe/capture.log`).
- **Système** : icône **tray** (Connecter/Déconnecter le SmartPAD, Rafraîchir les LED,
  Afficher/Masquer/Quitter), **fermer la fenêtre = masquer** (l'app reste active en fond), **démarrage avec Windows**
  (case à cocher, démarre réduit via l'argument `--minimized`).
- **Connexion** : **automatique au lancement** si le SmartPAD est branché (10 tentatives
  espacées de 3 s, le temps que Windows énumère l'appareil au boot), **basculable depuis le
  menu du tray** sans ouvrir la fenêtre (libellé + infobulle du tray reflètent l'état). Le
  backend est seul maître de l'état : il l'émet via l'événement `connection-changed` et la
  commande `midi_status`, le frontend ne fait que s'y aligner. Une déconnexion **manuelle**
  (UI ou tray) coupe les tentatives automatiques restantes.

## Config utilisateur
- Fichier JSON : `%APPDATA%\com.smartpaddeck.app\config.json` (créé auto avec un binding d'exemple).
- ⚠️ **NE PAS changer l'identifiant `com.smartpaddeck.app`** dans `tauri.conf.json` : ça
  déplacerait ce dossier et **orphelinerait la config** (bindings de l'utilisateur).

## Commandes
```bash
# Dev (fenêtre + hot-reload) :
cd smartpad-deck && npm run tauri dev
# Build release + installeur NSIS :
cd smartpad-deck && npm run tauri build
#   → smartpad-deck/src-tauri/target/release/bundle/nsis/SmartPad Deck_<version>_x64-setup.exe
#   → smartpad-deck/src-tauri/target/release/smartpad-deck.exe  (portable)
# Outils de test :
cd midi-probe && cargo run -- 60      # capture 60 s des messages MIDI IN
cd led-probe  && cargo run -- 8       # allume la grille 8 s puis éteint
```

## Notes de développement (pièges Windows)
- **Fermer la fenêtre masque dans le tray** (ne quitte pas) ; pour quitter : menu tray → Quitter.
- En **build/recompile**, si l'app tourne depuis `target/release/smartpad-deck.exe`, l'exe est
  **verrouillé** → fermer l'app (menu tray Quitter) avant de rebuild. La version installée
  (Program Files) ne verrouille pas `target/`.
- Le serveur `tauri dev` recompile/relance **automatiquement** à chaque changement Rust ; il
  garde le **port 1420** — si un vieux process reste, le libérer (Get-NetTCPConnection -LocalPort 1420).
- Le **défilement (scroll)** agit sur la **fenêtre au premier plan** : tester avec le navigateur
  focus, pas l'app. Sens actuel : knob à droite = défile vers le haut (inversable dans
  `actions.rs`, branche `Scroll` relatif, signe de `amount`).
- Warning de build « identifier finit par `.app` » : **sans effet sous Windows**, laissé exprès.
- Les **boutons de mode Clip/Set n'émettent aucun MIDI** : impossible de détecter le retour en
  Clip, d'où le réaffichage LED périodique plutôt qu'un déclenchement sur événement.
- ⚠️ **Knobs = potentiomètres absolus à course finie**, pas des encodeurs sans fin, et leur
  position est **inconnue tant qu'on ne les tourne pas**. En mode **relatif**, la baisse
  possible se limite donc à `position_actuelle / 127` → le volume peut se bloquer (ex. 73 %)
  sans que ce soit un bug. Détail + pistes de correction : `docs/knobs-mode-relatif.md`.

## Reste à faire / idées
- **Lot 2 (non commencé)** : action « **changer la sortie audio par défaut** » (basculer
  SPDIF ↔ DAC ↔ HDMI depuis un pad). Nécessite l'interface COM **non documentée `IPolicyConfig`**
  (CLSID `870af99c-...`, IID `f8679f50-...`, méthode `SetDefaultEndpoint` à l'index 13 du vtable)
  + énumération des périphériques avec leur nom convivial (IMMDeviceEnumerator + IPropertyStore /
  PKEY_Device_FriendlyName). Prévoir un sélecteur de périphérique dans l'UI.
- **Soft takeover des knobs** (piste privilégiée, à décider à l'usage) : mode absolu où le knob
  ne prend la main qu'au croisement du niveau courant → supprime la limite de course du mode
  relatif. Analyse complète : `docs/knobs-mode-relatif.md`.
- Idées knobs/pads restantes évoquées : mute par application, luminosité écran (DDC/CI), balance G/D.
- Réglages fins possibles : sensibilité/inversion du scroll, zone morte du jog, sensibilité jog.
