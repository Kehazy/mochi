import { tr } from "./i18n";
import type { Picture } from "./types";

export const MAX_PICTURES = 5;
/** Au-delà, les modèles réduisent l'image eux-mêmes : l'envoyer plus grande coûterait sans rien apporter. */
const MAX_SIDE = 1568;
const MAX_PNG = 1_500_000;

/** Taille affichée au modèle, proportions gardées. Une petite image n'est pas agrandie. */
export function fit(width: number, height: number) {
  const scale = Math.min(1, MAX_SIDE / Math.max(width, height));
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
}

export const pictureUrl = (p: Picture) => `data:${p.media_type};base64,${p.data}`;

/** Redessine l'image : elle est réduite, et ses métadonnées (lieu, appareil) disparaissent. */
export async function toPicture(file: Blob): Promise<Picture> {
  const bitmap = await createImageBitmap(file).catch(() => {
    throw tr("Cette image ne peut pas être lue. Essayez un fichier PNG ou JPEG.", "This image cannot be read. Try a PNG or JPEG file.");
  });
  const canvas = document.createElement("canvas");
  Object.assign(canvas, fit(bitmap.width, bitmap.height));
  const draw = canvas.getContext("2d")!;
  draw.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  bitmap.close();
  let url = canvas.toDataURL("image/png");
  if (url.length > MAX_PNG) {
    // Le JPEG n'a pas de transparence : sans fond blanc, elle deviendrait noire.
    draw.globalCompositeOperation = "destination-over";
    draw.fillStyle = "#fff";
    draw.fillRect(0, 0, canvas.width, canvas.height);
    url = canvas.toDataURL("image/jpeg", 0.88);
  }
  const [head, data] = url.split(",");
  return { media_type: head.slice(5, head.indexOf(";")), data };
}
