/** Les notes d'une version portent le français puis l'anglais. Garde la langue affichée, sans l'empreinte du fichier. */
export function notesIn(language: "fr" | "en", notes: string) {
  const [french, english] = notes.replaceAll("\r\n", "\n").replace(/^SHA-256.*$/m, "").split(/^\*\*English\*\*$/m);
  const chosen = language === "en" && english !== undefined ? english : french;
  return chosen.replace(/^\*\*Français\*\*$/m, "").trim();
}
