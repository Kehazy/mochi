import { locale, tr } from "./i18n";
import type { BrainModel, BrainStatus } from "./types";

/** Identifiant du fournisseur Mochi Brain. */
export const BRAIN = "mochi-brain";

/** Même identifiant que `Package::id` dans le moteur. */
export const modelId = (m: BrainModel) => (m.manifest ? `${m.manifest.name}-${m.manifest.version}` : "");

/** Version choisie par l'utilisateur. */
export const primary = (s: BrainStatus) => s.models.find((m) => m.path === s.active);

export function fileSize(bytes: number) {
  const units = tr("o Ko Mo Go To", "B KB MB GB TB").split(" ");
  const i = bytes < 1 ? 0 : Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  return `${(bytes / 1024 ** i).toLocaleString(locale(), { maximumFractionDigits: 1 })} ${units[i]}`;
}
