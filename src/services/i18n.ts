/**
 * Langue de l'interface. Chaque texte porte ses deux versions là où il est utilisé.
 * La langue est fixée avant le chargement de l'application (voir main.tsx) et la page est rechargée quand elle
 * change : les textes déclarés en constante sont donc toujours dans la bonne langue.
 */
export type Language = "fr" | "en";

let language: Language = "fr";

export function setLanguage(value: Language) {
  language = value;
  document.documentElement.lang = value;
}

export const tr = (fr: string, en: string) => (language === "en" ? en : fr);

/** Format des dates et des nombres. */
export const locale = () => (language === "en" ? "en-US" : "fr-FR");
