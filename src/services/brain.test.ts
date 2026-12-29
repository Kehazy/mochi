import { expect, test } from "vitest";
import { fileSize, modelId } from "./brain";
import type { BrainModel } from "./types";

test("identifie un modèle comme le moteur", () => {
  expect(modelId({ manifest: { name: "Essai", version: "2.0" } } as unknown as BrainModel)).toBe("Essai-2.0");
  expect(modelId({ manifest: null } as unknown as BrainModel)).toBe("");
});

test("affiche une taille lisible", () => {
  expect(fileSize(0)).toMatch(/^0 (o|B)$/);
  expect(fileSize(14)).toMatch(/^14 (o|B)$/);
  expect(fileSize(5 * 1024 ** 3)).toMatch(/^5 (Go|GB)$/);
});
