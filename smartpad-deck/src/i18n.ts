// Traduction de l'interface.
//
// Un seul catalogue pour toute l'application : le backend Rust n'émet plus de
// phrases, seulement des codes (voir `src-tauri/src/msg.rs`), et le menu du
// tray reçoit ses libellés déjà traduits d'ici. Ajouter une langue = ajouter un
// fichier dans `locales/` et l'enregistrer dans CATALOGUES ci-dessous.

import { fr } from "./locales/fr";
import { en } from "./locales/en";

export type Locale = "en" | "fr";
export type Catalogue = Record<string, string>;

const CATALOGUES: Record<Locale, Catalogue> = { en, fr };

/** Langues proposées dans le sélecteur, dans l'ordre d'affichage. */
export const LOCALES: { code: Locale; label: string }[] = [
  { code: "en", label: "English" },
  { code: "fr", label: "Français" },
];

const STORAGE_KEY = "smartpad.locale";
const FALLBACK: Locale = "en";

let current: Locale = FALLBACK;
/** Signale les clés absentes une seule fois chacune (voir `t`). */
const missing = new Set<string>();

function isLocale(v: string | null): v is Locale {
  return v === "en" || v === "fr";
}

/**
 * Langue à utiliser : choix explicite de l'utilisateur, sinon celle du système
 * si nous la parlons, sinon l'anglais. Un anglophone qui installe l'app la voit
 * donc en anglais sans rien régler.
 */
function detectLocale(): Locale {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (isLocale(saved)) return saved;
  } catch {
    /* stockage indisponible : on tombe sur la détection système */
  }
  const tags = navigator.languages?.length ? navigator.languages : [navigator.language];
  for (const tag of tags) {
    const base = tag.toLowerCase().split("-")[0];
    if (isLocale(base)) return base;
  }
  return FALLBACK;
}

export function getLocale(): Locale {
  return current;
}

/** Change la langue et la mémorise. N'actualise pas le DOM : voir `applyDom`. */
export function setLocale(locale: Locale): void {
  current = locale;
  document.documentElement.lang = locale;
  try {
    localStorage.setItem(STORAGE_KEY, locale);
  } catch {
    /* sans conséquence : la détection système reprendra au prochain lancement */
  }
}

/**
 * Traduit une clé. Les paramètres remplacent les marqueurs `{nom}`.
 *
 * Une clé inconnue est renvoyée telle quelle : c'est volontaire, car les
 * erreurs du backend qui n'ont pas de code i18n (messages COM, midir…) passent
 * par ici et doivent rester lisibles plutôt que de disparaître.
 */
export function t(key: string, params?: Record<string, string | number>): string {
  const table = CATALOGUES[current];
  let text = table[key] ?? CATALOGUES[FALLBACK][key];
  if (text === undefined) {
    if (!missing.has(key) && key.includes(".") && !key.includes(" ")) {
      missing.add(key);
      console.warn(`[i18n] clé absente : ${key}`);
    }
    text = key;
  }
  if (params) {
    for (const [name, value] of Object.entries(params)) {
      // split/join plutôt que replaceAll : le projet cible ES2020.
      text = text.split(`{${name}}`).join(String(value));
    }
  }
  return text;
}

/**
 * Traduit un message structuré venu du backend (`{ code, params }`), dont les
 * paramètres sont positionnels : `{0}`, `{1}`…
 */
export function tMsg(msg: { code: string; params?: string[] } | null | undefined): string {
  if (!msg) return "";
  const positional: Record<string, string> = {};
  (msg.params ?? []).forEach((v, i) => (positional[String(i)] = v));
  return t(msg.code, positional);
}

/**
 * Applique les traductions au DOM statique. Les éléments portent un attribut
 * `data-i18n` (texte), `data-i18n-title` (infobulle) ou `data-i18n-placeholder`.
 * Rappelée à chaque changement de langue.
 */
export function applyDom(root: ParentNode = document): void {
  root.querySelectorAll<HTMLElement>("[data-i18n]").forEach((el) => {
    el.textContent = t(el.dataset.i18n!);
  });
  root.querySelectorAll<HTMLElement>("[data-i18n-title]").forEach((el) => {
    el.title = t(el.dataset.i18nTitle!);
  });
  root.querySelectorAll<HTMLElement>("[data-i18n-placeholder]").forEach((el) => {
    (el as HTMLInputElement).placeholder = t(el.dataset.i18nPlaceholder!);
  });
}

/** Initialise la langue au démarrage, avant tout rendu. */
export function initLocale(): Locale {
  setLocale(detectLocale());
  return current;
}
