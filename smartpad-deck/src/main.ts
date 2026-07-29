import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { enable, disable, isEnabled } from "@tauri-apps/plugin-autostart";

// ===== Types (miroir des structs Rust) =====
interface MidiEvent {
  timestamp_ms: number;
  raw: string;
  kind: string;
  channel: number | null;
  data1: number | null;
  data2: number | null;
}
interface ActionFired {
  label: string;
  result: string;
  ok: boolean;
}
// État de la connexion MIDI : le backend peut la changer seul (tray, démarrage auto).
interface MidiStatus {
  connected: boolean;
  port: string | null;
  error: string | null;
}
type ActionType =
  | "keystroke"
  | "launch_app"
  | "open_url"
  | "open_folder"
  | "open_file"
  | "volume_up"
  | "volume_down"
  | "volume_mute"
  | "mic_toggle"
  | "volume_knob"
  | "volume_set"
  | "app_volume"
  | "mic_volume"
  | "scroll"
  | "media_play_pause"
  | "media_next"
  | "media_prev";
interface Action {
  type: ActionType;
  keys?: string[];
  path?: string;
  args?: string[];
  url?: string;
  app?: string;
  absolute?: boolean;
  zoom?: boolean;
}
interface Matcher {
  kind: "note_on" | "control_change";
  channel: number | null;
  number: number;
}
interface Binding {
  label: string;
  matcher: Matcher;
  action: Action;
  color: string | null;
  enabled: boolean;
}
interface Config {
  bindings: Binding[];
}

// ===== Constantes UI =====
const COLORS: { name: string | null; label: string; hex: string }[] = [
  { name: null, label: "Éteint", hex: "#2c313d" },
  { name: "rouge", label: "Rouge", hex: "#ff3b30" },
  { name: "vert", label: "Vert", hex: "#37d67a" },
  { name: "bleu", label: "Bleu", hex: "#3b82f6" },
  { name: "violet", label: "Violet", hex: "#a855f7" },
  { name: "cyan", label: "Cyan", hex: "#22d3ee" },
  { name: "jaune", label: "Jaune", hex: "#eab308" },
  { name: "blanc", label: "Blanc", hex: "#f5f5f5" },
];
const PAD_ACTION_TYPES: { v: string; label: string }[] = [
  { v: "none", label: "Aucune" },
  { v: "keystroke", label: "Raccourci clavier" },
  { v: "launch_app", label: "Lancer une application" },
  { v: "open_url", label: "Ouvrir une URL" },
  { v: "open_folder", label: "Ouvrir un dossier (Explorateur)" },
  { v: "open_file", label: "Ouvrir un fichier" },
  { v: "volume_up", label: "Volume +" },
  { v: "volume_down", label: "Volume −" },
  { v: "volume_mute", label: "Sourdine (haut-parleurs)" },
  { v: "mic_toggle", label: "Micro on/off" },
  { v: "media_play_pause", label: "Média : Lecture/Pause" },
  { v: "media_next", label: "Média : Suivant" },
  { v: "media_prev", label: "Média : Précédent" },
];
// Fonctions possibles pour un knob (rotatif).
const KNOB_KINDS = [
  { v: "volume_master", label: "Volume général" },
  { v: "app_volume", label: "Volume d'une application" },
  { v: "mic_volume", label: "Volume du micro" },
  { v: "scroll", label: "Défilement / Zoom" },
];
// Banques d'encodeurs (colonne gauche du SmartPAD). CC knob = banque*16 + index.
const BANKS = ["Volume", "Send A", "Send B", "Pan", "Control 1", "Control 2", "Control 3", "Control 4"];
const MAX_ROWS = 500;

function colorHex(name: string | null | undefined): string {
  return COLORS.find((c) => c.name === (name ?? null))?.hex ?? "#2c313d";
}

// ===== État =====
let config: Config = { bindings: [] };
let selectedPad: number | null = null; // note du pad sélectionné
let selectedKnob: number | null = null; // CC du knob sélectionné
let selectedBank = 0; // banque affichée dans l'app (anneau)
let activeBankOnDevice: number | null = null; // banque active sur le SmartPAD (couleur pleine)
const knobValues = new Map<number, number>(); // dernière valeur vue par CC (0-127), pour l'aiguille
const knobSeen = new Set<number>(); // CC dont la valeur a été confirmée depuis cette connexion
let pick: { mode: "move" | "copy"; pad: number } | null = null; // déplacement/copie en cours
let learnMode = false;
let connected = false;
let count = 0;
let unlistenConn: UnlistenFn | null = null;
let unlistenMidi: UnlistenFn | null = null;
let unlistenAction: UnlistenFn | null = null;

// ===== Références DOM =====
const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel)!;
const portSelect = $<HTMLSelectElement>("#port-select");
const refreshBtn = $<HTMLButtonElement>("#refresh-btn");
const connectBtn = $<HTMLButtonElement>("#connect-btn");
const ledsBtn = $<HTMLButtonElement>("#leds-btn");
const statusEl = $<HTMLSpanElement>("#status");
const padGrid = $<HTMLDivElement>("#pad-grid");
const bankCol = $<HTMLDivElement>("#bank-col");
const knobRow = $<HTMLDivElement>("#knob-row");
const editor = $<HTMLDivElement>("#editor");
const logBody = $<HTMLTableSectionElement>("#log-body");
const emptyHint = $<HTMLParagraphElement>("#empty-hint");
const counterEl = $<HTMLSpanElement>("#counter");
const toasts = $<HTMLDivElement>("#toasts");
const pickBanner = $<HTMLDivElement>("#pick-banner");

// ===== Helpers config =====
function padBinding(note: number): Binding | undefined {
  return config.bindings.find((b) => b.matcher.kind === "note_on" && b.matcher.number === note);
}
function knobBinding(cc: number): Binding | undefined {
  return config.bindings.find((b) => b.matcher.kind === "control_change" && b.matcher.number === cc);
}
async function persist(): Promise<void> {
  await invoke("save_config", { config });
}

// ===== Onglets =====
function setupTabs(): void {
  document.querySelectorAll<HTMLButtonElement>(".tab").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".tab").forEach((b) => b.classList.remove("tab--active"));
      btn.classList.add("tab--active");
      const tab = btn.dataset.tab;
      $("#tab-config").classList.toggle("hidden", tab !== "config");
      $("#tab-monitor").classList.toggle("hidden", tab !== "monitor");
    });
  });
}

// ===== Banques (colonne gauche) =====
function renderBanks(): void {
  bankCol.innerHTML = "";
  BANKS.forEach((name, i) => {
    const btn = document.createElement("button");
    let cls = "bank";
    if (activeBankOnDevice === i) cls += " bank--active-device"; // active sur le SmartPAD
    if (selectedBank === i) cls += " bank--selected"; // sélection dans l'app (anneau)
    btn.className = cls;
    btn.textContent = name;
    btn.title = activeBankOnDevice === i ? `${name} — active sur le SmartPAD` : name;
    btn.addEventListener("click", () => {
      cancelPick();
      selectedBank = i;
      renderBanks();
      renderKnobRow();
    });
    bankCol.appendChild(btn);
  });
}

// ===== Rangée de knobs (haut) =====
function renderKnobRow(): void {
  knobRow.innerHTML = "";
  for (let k = 0; k < 8; k++) {
    const cc = selectedBank * 16 + k;
    const b = knobBinding(cc);
    const el = document.createElement("button");
    el.className = "knob" + (b ? " knob--bound" : "") + (selectedKnob === cc ? " knob--selected" : "");
    el.dataset.cc = String(cc);
    el.innerHTML = `
      <span class="knob-dial"></span>
      <span class="knob-idx">${k + 1}</span>
      ${b ? `<span class="knob-tag">${escapeHtml(b.label || "vol")}</span>` : ""}`;
    applyKnobValue(el, knobValues.get(cc));
    el.addEventListener("click", () => selectKnob(cc));
    knobRow.appendChild(el);
  }
}

// Position de l'aiguille : 0 → −135° (bas à gauche), 64 → 0° (en haut), 127 → +135° (bas à droite).
function knobAngle(value: number): number {
  return -135 + (value / 127) * 270;
}

// Oriente l'aiguille d'un knob. Trois états, car le SmartPAD n'émet rien tant
// qu'on ne touche pas un potentiomètre :
//   - aucune valeur connue      → aiguille au neutre, très estompée ;
//   - valeur d'une session passée → aiguille positionnée, estompée (peut avoir
//     bougé entre-temps, se corrige au premier mouvement) ;
//   - valeur vue depuis cette connexion → aiguille pleine, valeur certaine.
function applyKnobValue(el: HTMLElement, value: number | undefined): void {
  const cc = Number(el.dataset.cc);
  const label = knobBinding(cc)?.label;
  const stale = value !== undefined && !knobSeen.has(cc);
  el.classList.toggle("knob--unknown", value === undefined);
  el.classList.toggle("knob--stale", stale);
  el.style.setProperty("--knob-angle", `${value === undefined ? 0 : knobAngle(value)}deg`);
  el.title =
    `CC ${cc}${label ? ` — ${label}` : ""}\n` +
    (value === undefined
      ? "Valeur inconnue — tourne le knob pour la découvrir"
      : `Valeur : ${value} / 127 (${Math.round((value / 127) * 100)} %)` +
        (stale ? "\nMémorisée d'une session précédente — à confirmer en tournant le knob" : ""));
}

// Mémorise la valeur reçue d'un knob et bouge l'aiguille si ce knob est affiché.
function updateKnobValue(cc: number, value: number): void {
  knobValues.set(cc, value);
  knobSeen.add(cc);
  saveKnobValues();
  const el = knobRow.querySelector<HTMLElement>(`.knob[data-cc="${cc}"]`);
  if (el) applyKnobValue(el, value);
}

// ===== Persistance des positions de knobs =====
// Conservées entre deux connexions ET entre deux lancements : une position
// éventuellement périmée reste plus utile qu'une aiguille vide, et le premier
// mouvement la corrige. Stockées dans le webview (localStorage), pas dans
// config.json qui ne contient que les bindings.
const KNOBS_STORAGE_KEY = "smartpad.knobValues";
let saveKnobsTimer: number | undefined;

function loadKnobValues(): void {
  try {
    const raw = localStorage.getItem(KNOBS_STORAGE_KEY);
    if (!raw) return;
    for (const [cc, v] of Object.entries(JSON.parse(raw) as Record<string, number>)) {
      const n = Number(cc);
      if (Number.isInteger(n) && typeof v === "number" && v >= 0 && v <= 127) knobValues.set(n, v);
    }
  } catch {
    /* stockage illisible : on repart sur des aiguilles vides */
  }
}

// Écriture différée : une rotation de knob génère des dizaines de messages.
function saveKnobValues(): void {
  if (saveKnobsTimer !== undefined) return;
  saveKnobsTimer = window.setTimeout(() => {
    saveKnobsTimer = undefined;
    try {
      localStorage.setItem(KNOBS_STORAGE_KEY, JSON.stringify(Object.fromEntries(knobValues)));
    } catch {
      /* quota ou stockage indisponible : sans conséquence, c'est du confort */
    }
  }, 1000);
}

// ===== Grille de pads (8×8, mode Clip : note = ligne*16 + colonne) =====
function renderGrid(): void {
  padGrid.innerHTML = "";
  padGrid.classList.toggle("picking", pick !== null);
  for (let row = 0; row < 8; row++) {
    for (let col = 0; col < 8; col++) {
      const note = row * 16 + col;
      const b = padBinding(note);
      const cell = document.createElement("button");
      cell.className = "pad";
      if (selectedPad === note) cell.classList.add("pad--selected");
      if (b) cell.classList.add("pad--bound");
      // Surbrillance des cibles valides pendant un déplacement/copie.
      if (pick?.mode === "move" && !b) cell.classList.add("pad--target");
      if (pick?.mode === "copy" && b && note !== pick.pad) cell.classList.add("pad--target");
      cell.style.setProperty("--pad-color", colorHex(b?.color));
      cell.innerHTML = `
        <span class="pad-note">${note}</span>
        <span class="pad-label">${b ? escapeHtml(b.label || actionSummary(b.action)) : ""}</span>`;
      cell.addEventListener("click", () => handlePadClick(note));

      // Glisser-déposer : déplacer un pad configuré vers un pad vide.
      if (b) {
        cell.draggable = true;
        cell.addEventListener("dragstart", (e) => e.dataTransfer?.setData("text/plain", String(note)));
      }
      cell.addEventListener("dragover", (e) => {
        if (!padBinding(note)) e.preventDefault(); // on n'accepte que les pads vides
      });
      cell.addEventListener("drop", (e) => {
        e.preventDefault();
        const src = Number(e.dataTransfer?.getData("text/plain"));
        if (!Number.isNaN(src)) movePad(src, note);
      });

      padGrid.appendChild(cell);
    }
  }
}

function handlePadClick(note: number): void {
  if (pick) {
    resolvePick(note);
    return;
  }
  selectPad(note);
}

function actionSummary(a: Action): string {
  switch (a.type) {
    case "keystroke":
      return (a.keys ?? []).join("+");
    case "launch_app":
      return "▶ " + (a.path ?? "");
    case "open_url":
      return "🔗 " + (a.url ?? "");
    case "open_folder":
      return "📁 " + (a.path ?? "");
    case "open_file":
      return "📄 " + (a.path ?? "");
    case "volume_up":
      return "Vol +";
    case "volume_down":
      return "Vol −";
    case "volume_mute":
      return "Mute";
    case "mic_toggle":
      return "🎙️ Micro on/off";
    case "volume_knob":
    case "volume_set":
      return "Volume";
    case "app_volume":
      return "🎚️ " + (a.app ?? "app");
    case "mic_volume":
      return "🎙️ Vol micro";
    case "scroll":
      return a.zoom ? "🔍 Zoom" : "🖱️ Défil.";
    case "media_play_pause":
      return "⏯️ Play/Pause";
    case "media_next":
      return "⏭️ Suivant";
    case "media_prev":
      return "⏮️ Précédent";
    default:
      return "";
  }
}

// ===== Sélection =====
function selectPad(note: number): void {
  selectedPad = note;
  selectedKnob = null;
  renderGrid();
  renderKnobRow();
  renderEditor();
}
function selectKnob(cc: number): void {
  cancelPick();
  selectedKnob = cc;
  selectedPad = null;
  const bank = Math.floor(cc / 16);
  if (bank >= 0 && bank < BANKS.length) selectedBank = bank;
  renderBanks();
  renderKnobRow();
  renderGrid();
  renderEditor();
}

// ===== Éditeur (pad OU knob) =====
function renderEditor(): void {
  if (selectedPad !== null) return renderPadEditor(selectedPad);
  if (selectedKnob !== null) return renderKnobEditor(selectedKnob);
  editor.innerHTML = `<p class="editor-empty">Sélectionne un pad ou un knob pour le configurer…</p>`;
}

function renderPadEditor(note: number): void {
  const row = Math.floor(note / 16);
  const col = note % 16;
  const b = padBinding(note);
  const type = b?.action.type ?? "none";

  const typeOptions = PAD_ACTION_TYPES.map(
    (t) => `<option value="${t.v}" ${t.v === type ? "selected" : ""}>${t.label}</option>`
  ).join("");
  const swatches = COLORS.map((c) => {
    const active = (b?.color ?? null) === c.name ? "swatch--active" : "";
    return `<button type="button" class="swatch ${active}" data-color="${c.name ?? ""}"
              style="--sw:${c.hex}" title="${c.label}"></button>`;
  }).join("");

  editor.innerHTML = `
    <div class="editor-head">
      <h3>Pad ligne ${row + 1}, colonne ${col + 1} <span class="hint">(note ${note})</span></h3>
    </div>
    <label class="field"><span>Libellé</span>
      <input id="ed-label" type="text" value="${escapeAttr(b?.label ?? "")}" placeholder="Nom affiché sur le pad" /></label>
    <label class="field"><span>Action</span>
      <select id="ed-type">${typeOptions}</select></label>
    <div id="ed-params">${paramsHtml(b?.action)}</div>
    <div class="field"><span>Couleur LED</span>
      <div class="swatches">${swatches}</div></div>
    <div class="editor-actions">
      <button id="ed-save" class="primary">Enregistrer</button>
      ${b ? `<button id="ed-delete" class="danger">Supprimer</button>` : ""}
    </div>
    <div class="editor-actions editor-actions--sub">
      ${b ? `<button id="ed-move" class="ghost">↔ Déplacer vers…</button>` : ""}
      <button id="ed-copy" class="ghost">⧉ Copier depuis…</button>
    </div>`;

  wireParams();
  $<HTMLSelectElement>("#ed-type").addEventListener("change", (e) => {
    const t = (e.target as HTMLSelectElement).value as ActionType | "none";
    $("#ed-params").innerHTML = paramsHtml(t === "none" ? undefined : { type: t as ActionType });
    wireParams();
  });
  editor.querySelectorAll<HTMLButtonElement>(".swatch").forEach((sw) => {
    sw.addEventListener("click", () => {
      editor.querySelectorAll(".swatch").forEach((s) => s.classList.remove("swatch--active"));
      sw.classList.add("swatch--active");
      const color = sw.dataset.color || null;
      if (connected && color) invoke("set_led", { pad: note, color }).catch(() => {});
    });
  });
  $("#ed-save").addEventListener("click", savePad);
  document.querySelector("#ed-delete")?.addEventListener("click", deletePad);
  document.querySelector("#ed-move")?.addEventListener("click", startMove);
  document.querySelector("#ed-copy")?.addEventListener("click", startCopy);
}

function actionToKnobKind(a: Action): string {
  switch (a.type) {
    case "app_volume":
      return "app_volume";
    case "mic_volume":
      return "mic_volume";
    case "scroll":
      return "scroll";
    default:
      return "volume_master";
  }
}
function isAbsolute(a: Action | undefined): boolean {
  return a?.type === "volume_set" || a?.absolute === true;
}
function modeSelectHtml(absolute: boolean): string {
  return `<label class="field"><span>Mode</span>
    <select id="k-mode">
      <option value="relative" ${!absolute ? "selected" : ""}>Relatif (part du niveau actuel)</option>
      <option value="absolute" ${absolute ? "selected" : ""}>Absolu (position = niveau)</option>
    </select></label>`;
}
function knobParamsHtml(kind: string, b: Binding | undefined): string {
  const absolute = isAbsolute(b?.action);
  switch (kind) {
    case "app_volume":
      return `<label class="field"><span>Application (nom d'exe)</span>
          <input id="k-app" list="k-app-list" value="${escapeAttr(b?.action.app ?? "")}" placeholder="ex. foobar2000.exe" />
          <datalist id="k-app-list"></datalist></label>
        <p class="hint">Lance l'app (et joue un son) pour qu'elle apparaisse dans la liste déroulante.</p>
        ${modeSelectHtml(absolute)}`;
    case "mic_volume":
      return modeSelectHtml(absolute);
    case "scroll":
      return `<label class="field checkbox">
          <input type="checkbox" id="k-zoom" ${b?.action.zoom ? "checked" : ""} />
          <span>Zoom (Ctrl + molette) au lieu du défilement</span></label>
        <label class="field"><span>Mode</span>
          <select id="k-mode">
            <option value="relative" ${!absolute ? "selected" : ""}>Relatif (défile selon la rotation)</option>
            <option value="absolute" ${absolute ? "selected" : ""}>Absolu / jog (défilement continu selon la position)</option>
          </select></label>
        <p class="hint">En mode jog : centre = arrêt ; plus tu tournes, plus ça défile vite, en continu (plus de limite de course).</p>`;
    default: // volume_master
      return modeSelectHtml(absolute);
  }
}

async function populateAppList(): Promise<void> {
  try {
    const apps = await invoke<string[]>("list_audio_sessions");
    const dl = document.querySelector<HTMLDataListElement>("#k-app-list");
    if (dl) dl.innerHTML = apps.map((a) => `<option value="${escapeAttr(a)}"></option>`).join("");
  } catch {
    /* silencieux */
  }
}

function renderKnobEditor(cc: number): void {
  const b = knobBinding(cc);
  const bank = Math.floor(cc / 16);
  const knob = cc % 16;
  const bankName = bank < BANKS.length ? BANKS[bank] : "?";
  const kind = b ? actionToKnobKind(b.action) : "volume_master";
  const kindOptions = KNOB_KINDS.map(
    (k) => `<option value="${k.v}" ${k.v === kind ? "selected" : ""}>${k.label}</option>`
  ).join("");

  editor.innerHTML = `
    <div class="editor-head">
      <h3>Knob ${knob + 1} <span class="hint">(${bankName} · CC ${cc})</span></h3>
    </div>
    <label class="field"><span>Libellé</span>
      <input id="k-label" type="text" value="${escapeAttr(b?.label ?? "")}" placeholder="ex. Volume Teams" /></label>
    <label class="field"><span>N° CC</span>
      <input id="k-cc" type="number" min="0" max="127" value="${cc}" /></label>
    <p class="hint">Astuce : « 🎯 Apprendre » en haut, puis tourne le knob pour capter son CC.</p>
    <label class="field"><span>Fonction</span><select id="k-kind">${kindOptions}</select></label>
    <div id="k-params">${knobParamsHtml(kind, b)}</div>
    <div class="editor-actions">
      <button id="k-save" class="primary">Enregistrer</button>
      ${b ? `<button id="k-delete" class="danger">Supprimer</button>` : ""}
    </div>`;

  if (kind === "app_volume") populateAppList();
  $<HTMLSelectElement>("#k-kind").addEventListener("change", (e) => {
    const k = (e.target as HTMLSelectElement).value;
    $("#k-params").innerHTML = knobParamsHtml(k, b);
    if (k === "app_volume") populateAppList();
  });
  $("#k-save").addEventListener("click", saveKnob);
  document.querySelector("#k-delete")?.addEventListener("click", () => deleteKnob(cc));
}

function paramsHtml(a: Action | undefined): string {
  switch (a?.type) {
    case "keystroke":
      return `<label class="field"><span>Combinaison</span>
        <input id="ed-keys" type="text" value="${escapeAttr((a.keys ?? []).join("+"))}"
          placeholder="ex. Meta+Shift+S" /></label>
        <p class="hint">Modificateurs : Meta (Windows), Ctrl, Shift, Alt. Séparés par « + ».</p>`;
    case "launch_app":
      return `<label class="field"><span>Application (.exe)</span>
        <div class="row-inline">
          <input id="ed-path" type="text" value="${escapeAttr(a.path ?? "")}" placeholder="Choisis un exécutable…" />
          <button type="button" class="ghost" id="browse-app">Parcourir…</button>
        </div></label>
        <label class="field"><span>Arguments (optionnel)</span>
        <input id="ed-args" type="text" value="${escapeAttr((a.args ?? []).join(" "))}"
          placeholder="séparés par des espaces" /></label>`;
    case "open_url":
      return `<label class="field"><span>URL</span>
        <input id="ed-url" type="text" value="${escapeAttr(a.url ?? "")}" placeholder="https://exemple.com" /></label>`;
    case "open_folder":
      return `<label class="field"><span>Dossier</span>
        <div class="row-inline">
          <input id="ed-path" type="text" value="${escapeAttr(a.path ?? "")}" placeholder="Choisis un dossier…" />
          <button type="button" class="ghost" id="browse-folder">Parcourir…</button>
        </div></label>`;
    case "open_file":
      return `<label class="field"><span>Fichier</span>
        <div class="row-inline">
          <input id="ed-path" type="text" value="${escapeAttr(a.path ?? "")}" placeholder="Choisis un fichier…" />
          <button type="button" class="ghost" id="browse-file">Parcourir…</button>
        </div></label>`;
    default:
      return "";
  }
}

function wireParams(): void {
  const setPath = (v: unknown) => {
    if (typeof v === "string") $<HTMLInputElement>("#ed-path").value = v;
  };
  document.querySelector("#browse-app")?.addEventListener("click", async () => {
    setPath(await open({ multiple: false, filters: [{ name: "Exécutables", extensions: ["exe", "bat", "cmd"] }] }));
  });
  document.querySelector("#browse-folder")?.addEventListener("click", async () => {
    setPath(await open({ directory: true }));
  });
  document.querySelector("#browse-file")?.addEventListener("click", async () => {
    setPath(await open({ multiple: false }));
  });
}

function currentActionFromEditor(): Action | null {
  const type = $<HTMLSelectElement>("#ed-type").value;
  switch (type) {
    case "none":
      return null;
    case "keystroke": {
      const keys = $<HTMLInputElement>("#ed-keys").value.split("+").map((k) => k.trim()).filter(Boolean);
      return { type: "keystroke", keys };
    }
    case "launch_app": {
      const path = $<HTMLInputElement>("#ed-path").value.trim();
      const args = $<HTMLInputElement>("#ed-args").value.split(" ").map((s) => s.trim()).filter(Boolean);
      return { type: "launch_app", path, args };
    }
    case "open_url":
      return { type: "open_url", url: $<HTMLInputElement>("#ed-url").value.trim() };
    case "open_folder":
      return { type: "open_folder", path: $<HTMLInputElement>("#ed-path").value.trim() };
    case "open_file":
      return { type: "open_file", path: $<HTMLInputElement>("#ed-path").value.trim() };
    default:
      return { type: type as ActionType };
  }
}

async function savePad(): Promise<void> {
  if (selectedPad === null) return;
  const note = selectedPad;
  const action = currentActionFromEditor();
  const label = $<HTMLInputElement>("#ed-label").value.trim();
  const activeSwatch = editor.querySelector<HTMLButtonElement>(".swatch--active");
  const color = activeSwatch ? activeSwatch.dataset.color || null : null;

  config.bindings = config.bindings.filter(
    (b) => !(b.matcher.kind === "note_on" && b.matcher.number === note)
  );
  if (action) {
    config.bindings.push({
      label,
      matcher: { kind: "note_on", channel: null, number: note },
      action,
      color,
      enabled: true,
    });
  }
  await persist();
  renderGrid();
  renderEditor();
  showToastText("Pad enregistré", true);
}

async function deletePad(): Promise<void> {
  if (selectedPad === null) return;
  const note = selectedPad;
  config.bindings = config.bindings.filter(
    (b) => !(b.matcher.kind === "note_on" && b.matcher.number === note)
  );
  await persist();
  renderGrid();
  renderEditor();
}

// ===== Déplacer / Copier une config de pad =====
/** Déplace la config du pad `src` vers le pad `dest` (uniquement si dest est vide). */
async function movePad(src: number, dest: number): Promise<void> {
  if (src === dest) return;
  if (padBinding(dest)) {
    showToastText("Destination occupée — choisis un pad vide", false);
    return;
  }
  const b = padBinding(src);
  if (!b) return;
  b.matcher.number = dest; // on ré-adresse le binding
  await persist();
  cancelPick();
  selectPad(dest);
  showToastText(`Config déplacée vers note ${dest}`, true);
}

/** Copie la config du pad `src` vers le pad `dest` (écrase la config de dest). */
async function copyPad(src: number, dest: number): Promise<void> {
  const s = padBinding(src);
  if (!s) {
    showToastText("Pad source vide — choisis un pad configuré", false);
    return;
  }
  config.bindings = config.bindings.filter(
    (b) => !(b.matcher.kind === "note_on" && b.matcher.number === dest)
  );
  config.bindings.push({
    label: s.label,
    matcher: { kind: "note_on", channel: null, number: dest },
    action: JSON.parse(JSON.stringify(s.action)), // clone profond
    color: s.color,
    enabled: true,
  });
  await persist();
  cancelPick();
  selectPad(dest);
  showToastText(`Config copiée depuis note ${src}`, true);
}

function startMove(): void {
  if (selectedPad === null || !padBinding(selectedPad)) return;
  pick = { mode: "move", pad: selectedPad };
  showPickBanner("↔ Déplacement : clique un pad VIDE (ou glisse-dépose). Échap pour annuler.");
  renderGrid();
}
function startCopy(): void {
  if (selectedPad === null) return;
  pick = { mode: "copy", pad: selectedPad };
  showPickBanner("⧉ Copie : clique le pad SOURCE à dupliquer. Échap pour annuler.");
  renderGrid();
}
function resolvePick(clicked: number): void {
  if (!pick) return;
  if (clicked === pick.pad) {
    cancelPick();
    return;
  }
  if (pick.mode === "move") {
    movePad(pick.pad, clicked); // pick.pad = source, clicked = destination vide
  } else {
    copyPad(clicked, pick.pad); // clicked = source, pick.pad = destination
  }
}
function cancelPick(): void {
  if (!pick) return;
  pick = null;
  hidePickBanner();
  renderGrid();
}
function showPickBanner(text: string): void {
  pickBanner.textContent = text;
  pickBanner.classList.remove("hidden");
}
function hidePickBanner(): void {
  pickBanner.classList.add("hidden");
}

async function saveKnob(): Promise<void> {
  if (selectedKnob === null) return;
  const oldCc = selectedKnob;
  const newCc = Number($<HTMLInputElement>("#k-cc").value);
  if (Number.isNaN(newCc)) return;
  const label = $<HTMLInputElement>("#k-label").value.trim();
  const kind = $<HTMLSelectElement>("#k-kind").value;
  const absolute = document.querySelector<HTMLSelectElement>("#k-mode")?.value === "absolute";

  let action: Action;
  switch (kind) {
    case "app_volume":
      action = { type: "app_volume", app: $<HTMLInputElement>("#k-app").value.trim(), absolute };
      break;
    case "mic_volume":
      action = { type: "mic_volume", absolute };
      break;
    case "scroll":
      action = { type: "scroll", zoom: $<HTMLInputElement>("#k-zoom").checked, absolute };
      break;
    default:
      action = { type: absolute ? "volume_set" : "volume_knob" };
  }

  config.bindings = config.bindings.filter(
    (b) => !(b.matcher.kind === "control_change" && (b.matcher.number === oldCc || b.matcher.number === newCc))
  );
  config.bindings.push({
    label,
    matcher: { kind: "control_change", channel: null, number: newCc },
    action,
    color: null,
    enabled: true,
  });
  await persist();
  selectKnob(newCc);
  showToastText("Knob enregistré", true);
}

async function deleteKnob(cc: number): Promise<void> {
  config.bindings = config.bindings.filter(
    (b) => !(b.matcher.kind === "control_change" && b.matcher.number === cc)
  );
  await persist();
  renderKnobRow();
  renderEditor();
}

// ===== Mode « Apprendre » global (pad ou knob) =====
function toggleLearn(): void {
  learnMode = !learnMode;
  const btn = $<HTMLButtonElement>("#learn-global");
  btn.textContent = learnMode ? "⏳ Actionne un pad/knob…" : "🎯 Apprendre";
  btn.classList.toggle("learning", learnMode);
}
function stopLearn(): void {
  learnMode = false;
  const btn = $<HTMLButtonElement>("#learn-global");
  btn.textContent = "🎯 Apprendre";
  btn.classList.remove("learning");
}

// ===== Moniteur =====
function appendRow(ev: MidiEvent): void {
  emptyHint.style.display = "none";
  const tr = document.createElement("tr");
  tr.className = rowClass(ev.kind);
  const cell = (v: string | number | null, cls: string) => {
    const td = document.createElement("td");
    td.className = cls;
    td.textContent = v === null ? "—" : String(v);
    return td;
  };
  tr.appendChild(cell(ev.timestamp_ms, "c-time"));
  tr.appendChild(cell(ev.raw, "c-raw"));
  tr.appendChild(cell(ev.kind, "c-type"));
  tr.appendChild(cell(ev.channel, "c-ch"));
  tr.appendChild(cell(ev.data1, "c-d1"));
  tr.appendChild(cell(ev.data2, "c-d2"));
  logBody.prepend(tr);
  while (logBody.childElementCount > MAX_ROWS) logBody.lastElementChild?.remove();
  count += 1;
  counterEl.textContent = `${count} message${count > 1 ? "s" : ""}`;
}
function rowClass(kind: string): string {
  if (kind.startsWith("Note On") && !kind.includes("=Off")) return "row--noteon";
  if (kind.startsWith("Note Off") || kind.includes("=Off")) return "row--noteoff";
  if (kind.startsWith("Control Change")) return "row--cc";
  return "row--other";
}

// Réception d'un message : apprentissage global éventuel + monitoring.
function onMidi(ev: MidiEvent): void {
  // Détection de la banque active sur le SmartPAD via le CC d'un knob (CC = banque*16 + knob, knob 0-7).
  if (ev.kind.startsWith("Control Change") && ev.data1 !== null) {
    const cc = ev.data1;
    const bank = Math.floor(cc / 16);
    if (cc % 16 < 8 && bank < BANKS.length && activeBankOnDevice !== bank) {
      activeBankOnDevice = bank;
      renderBanks();
    }
    // Position du potentiomètre : on ne la connaît que par ce qu'il émet.
    if (ev.data2 !== null) updateKnobValue(cc, ev.data2);
  }

  if (learnMode && ev.data1 !== null) {
    if (ev.kind.startsWith("Note On") && !ev.kind.includes("=Off")) {
      stopLearn();
      selectPad(ev.data1);
      showToastText(`Pad appris : note ${ev.data1}`, true);
      return;
    }
    if (ev.kind.startsWith("Control Change")) {
      stopLearn();
      selectKnob(ev.data1);
      showToastText(`Knob appris : CC ${ev.data1}`, true);
      return;
    }
  }
  appendRow(ev);
}

// ===== Toasts =====
function showToast(a: ActionFired): void {
  buildToast(a.label || "Action", a.result, a.ok);
}
function showToastText(text: string, ok: boolean): void {
  buildToast(text, "", ok);
}
function buildToast(title: string, sub: string, ok: boolean): void {
  const el = document.createElement("div");
  el.className = `toast ${ok ? "toast--ok" : "toast--err"}`;
  el.innerHTML = `<strong>${escapeHtml(title)}</strong>${sub ? `<span>${escapeHtml(sub)}</span>` : ""}`;
  toasts.appendChild(el);
  setTimeout(() => el.classList.add("toast--show"), 10);
  setTimeout(() => {
    el.classList.remove("toast--show");
    setTimeout(() => el.remove(), 250);
  }, 2500);
}

// ===== Connexion / ports =====
async function loadPorts(): Promise<void> {
  try {
    const ports = await invoke<string[]>("list_midi_ports");
    portSelect.innerHTML = "";
    ports.forEach((name, index) => {
      const opt = document.createElement("option");
      opt.value = String(index);
      opt.textContent = `[${index}] ${name}`;
      portSelect.appendChild(opt);
    });
    const smart = ports.findIndex((n) => n.toLowerCase().includes("smartpad"));
    if (smart >= 0) portSelect.value = String(smart);
  } catch (err) {
    setStatus("error", `Erreur ports : ${err}`);
  }
}
function setStatus(kind: "on" | "off" | "error", text: string): void {
  statusEl.textContent = text;
  statusEl.className = `status status--${kind === "on" ? "on" : kind === "error" ? "error" : "off"}`;
}
async function connect(): Promise<void> {
  const portIndex = Number(portSelect.value);
  if (Number.isNaN(portIndex)) return setStatus("error", "Aucun port sélectionné");
  try {
    await invoke<string>("start_midi", { portIndex });
  } catch (err) {
    setStatus("error", `${err}`);
  }
  // L'UI est mise à jour par l'événement "connection-changed" émis par le backend.
}
async function disconnect(): Promise<void> {
  try {
    await invoke("stop_midi");
  } catch (err) {
    setStatus("error", `${err}`);
  }
}

// Reflète l'état réel du backend : la connexion peut aussi venir du menu du
// tray ou de la connexion automatique au démarrage.
function applyConnection(status: MidiStatus): void {
  connected = status.connected;
  connectBtn.textContent = connected ? "Déconnecter" : "Connecter";
  connectBtn.classList.toggle("danger", connected);
  if (status.error) setStatus("error", status.error);
  else if (connected) setStatus("on", `Connecté — ${status.port ?? ""}`);
  else setStatus("off", "Déconnecté");

  // Changement d'état : les positions mémorisées restent affichées, mais
  // redeviennent « à confirmer » (le knob a pu être tourné hors ligne).
  if (knobSeen.size > 0) {
    knobSeen.clear();
    renderKnobRow();
  }

  // Aligne la liste déroulante sur le port réellement ouvert.
  if (status.port) {
    const opt = [...portSelect.options].find((o) => o.textContent?.includes(status.port!));
    if (opt) portSelect.value = opt.value;
  }
}

// Réaffiche les couleurs des pads : le SmartPAD éteint tout quand on passe par
// le mode Set (barres de niveau des knobs) et ne les restaure pas en revenant en Clip.
async function refreshLeds(): Promise<void> {
  if (!connected) return showToastText("Connecte le SmartPAD d'abord", false);
  try {
    await invoke("apply_leds");
    showToastText("LED rafraîchies", true);
  } catch (err) {
    showToastText(`${err}`, false);
  }
}

// Abonnements aux événements du backend, indépendants du bouton Connecter :
// le moniteur doit fonctionner même quand la connexion vient du tray.
async function setupEvents(): Promise<void> {
  if (!unlistenMidi) unlistenMidi = await listen<MidiEvent>("midi-message", (e) => onMidi(e.payload));
  if (!unlistenAction) unlistenAction = await listen<ActionFired>("action-fired", (e) => showToast(e.payload));
  if (!unlistenConn)
    unlistenConn = await listen<MidiStatus>("connection-changed", (e) => applyConnection(e.payload));
}

// ===== Démarrage automatique avec Windows =====
async function setupAutostart(): Promise<void> {
  const cb = document.querySelector<HTMLInputElement>("#autostart-cb");
  if (!cb) return;
  try {
    cb.checked = await isEnabled();
  } catch {
    /* indisponible (ex. en mode dev) */
  }
  cb.addEventListener("change", async () => {
    try {
      if (cb.checked) await enable();
      else await disable();
      showToastText(cb.checked ? "Démarrage auto activé" : "Démarrage auto désactivé", true);
    } catch (err) {
      cb.checked = !cb.checked; // revert
      showToastText(`Autostart indisponible : ${err}`, false);
    }
  });
}

// ===== Utilitaires =====
function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
}
function escapeAttr(s: string): string {
  return escapeHtml(s);
}

// ===== Init =====
connectBtn.addEventListener("click", () => (connected ? disconnect() : connect()));
ledsBtn.addEventListener("click", refreshLeds);
refreshBtn.addEventListener("click", loadPorts);
$("#learn-global").addEventListener("click", toggleLearn);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") cancelPick();
});
$("#clear-btn").addEventListener("click", () => {
  logBody.innerHTML = "";
  count = 0;
  counterEl.textContent = "0 message";
  emptyHint.style.display = "";
});

window.addEventListener("DOMContentLoaded", async () => {
  setupTabs();
  loadKnobValues();
  await setupEvents();
  await loadPorts();
  // La connexion peut déjà être ouverte (démarrage auto ou menu du tray).
  try {
    applyConnection(await invoke<MidiStatus>("midi_status"));
  } catch {
    /* backend indisponible : on reste sur « Déconnecté » */
  }
  try {
    config = await invoke<Config>("get_config");
  } catch {
    config = { bindings: [] };
  }
  renderBanks();
  renderKnobRow();
  renderGrid();
  renderEditor();
  setupAutostart();
});
