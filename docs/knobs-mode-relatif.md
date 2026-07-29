# Knobs : limite du mode « relatif » (course finie des potentiomètres)

> Statut : **problème compris, correctif non implémenté** (28/07/2026).
> Piste privilégiée si le besoin se confirme à l'usage : **piste 1 — absolu avec soft takeover**.

## Symptôme observé

Knob 2 mappé sur « volume de l'application Spotify », mode laissé sur **Relatif** (valeur par
défaut de l'éditeur). Impossible de descendre le volume de Spotify **sous 73 %** : arrivé en
butée basse du knob, plus rien ne bouge.

Après être passé en **Absolu** puis revenu en **Relatif**, le knob fonctionne « normalement »
et permet de descendre jusqu'à 0.

## Ce n'est pas un bug de prise en compte du mode

Vérification faite dans `%APPDATA%\com.smartpaddeck.app\config.json` : le binding contient bien
`{"type": "app_volume", "app": "Spotify.exe", "absolute": false}` — donc *relatif* — **avant
comme après** l'aller-retour Absolu → Relatif. Le mode enregistré n'a jamais changé.

Le frontend écrit correctement `absolute: false` quand le sélecteur vaut « Relatif »
(`smartpad-deck/src/main.ts:665`), et Rust le lit tel quel.

## Cause réelle : matérielle

Les knobs du SmartPAD **ne sont pas des encodeurs sans fin** : ce sont des **potentiomètres
absolus** de course finie qui envoient une valeur CC bornée `0..127`. Comme ils n'ont pas de
butée mécanique franche, on a l'*impression* de knobs infinis, mais les valeurs basse et haute
sont bien bornées. Et l'application **ne connaît pas la position courante d'un knob tant que
l'utilisateur ne l'a pas tourné** : à la création d'une nouvelle config, la position de départ
est inconnue.

Chaîne de calcul du mode relatif :

| Étape | Fichier | Rôle |
|---|---|---|
| `delta = valeur_actuelle − valeur_précédente` du CC | `smartpad-deck/src-tauri/src/engine.rs:50` | variation depuis le dernier message (0 au tout premier, faute de référence) |
| `adjust_app_volume(app, delta / 127.0)` | `smartpad-deck/src-tauri/src/actions.rs:44` | conversion en variation de volume, **rapport 1:1** |
| `nouveau = (courant + delta).clamp(0.0, 1.0)` | `smartpad-deck/src-tauri/src/audio.rs:107` | application au mélangeur Windows |

Conséquence : **toute la course du knob = 100 points de volume**. La baisse maximale possible
depuis l'endroit où le knob se trouve physiquement vaut `position / 127`.

Cas observé : Spotify à 100 %, knob à ~27 % de sa course (CC ≈ 34) → une fois le knob à fond à
gauche, la marge est épuisée et le volume plafonne à `100 − 27 = 73 %`. Le knob est en butée,
`delta` devient 0, plus rien ne bouge.

Le passage en Absolu a fait suivre le volume à la position du knob (donc jusqu'à 0), ce qui a
**réaligné knob et volume** ; le retour en Relatif repartait d'un knob en bas de course avec un
volume bas, d'où l'impression que « ça marche enfin ». Le blocage réapparaîtra dès que les deux
se désaligneront — par exemple si l'application ou Windows modifie le volume de son côté.

## À faire / à ne pas faire en attendant

- **À ne pas faire** : considérer le mode relatif comme un mode « sans limite ». Il n'est
  confortable que tant que la position du knob reste alignée avec le niveau réel.
- **Contournement immédiat** : réaligner en passant brièvement en Absolu (ou en amenant le knob
  en butée basse une fois le volume à 0), puis revenir en Relatif si on préfère ce mode.
- Le mode **jog** du défilement (`Scroll { absolute: true }`) n'a pas ce problème : la position
  y règle une *vitesse*, pas une valeur — d'où l'absence de limite de course.

## Pistes de correction

### 1. Absolu avec « soft takeover » (recommandée)

Le standard sur ce type de matériel. Le knob **ne prend la main que lorsque sa position croise
le niveau courant** de la cible ; tant qu'il n'a pas croisé, les mouvements sont ignorés.

- Avantages : pas de saut brutal au premier mouvement, **course entière toujours accessible**,
  le blocage disparaît par construction, et le problème de « position initiale inconnue » est
  résolu proprement (on attend le croisement au lieu de supposer).
- Implémentation : mémoriser **par knob** (clé `(canal, CC)`, à côté de `last_cc` dans
  `Engine`) si la prise en main a eu lieu. À **réinitialiser** :
  - à chaque connexion MIDI,
  - à chaque changement de banque (le même knob physique change de CC),
  - à chaque modification de la config du knob.
- Détail : avant la prise en main, il faut lire le niveau courant de la cible pour comparer —
  donc l'état ne peut pas vivre uniquement dans `engine.rs`, la comparaison a sa place dans
  `actions.rs` (qui a déjà accès à `audio`/`volume`).
- Option ergonomique : afficher dans l'UI que le knob « attend le croisement » (LED ou moniteur).

### 2. Facteur d'accélération sur le relatif

Rotation rapide → grands pas, rotation lente → réglage fin (comme l'accélération de la souris).

- Avantage : réduit fortement la gêne, une fraction de course suffit à parcourir tout le volume.
- Limite : **n'élimine pas** le problème — le knob peut toujours arriver en butée avant la cible.

### 3. Basculer ces knobs en Absolu

Zéro code : la position du knob dicte le niveau.

- Limite : saut brutal du volume dès qu'on effleure le knob s'il est désaligné.
