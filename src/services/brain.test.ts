import { expect, test } from "vitest";
import { fileSize, modelId, primary } from "./brain";
import type { BrainModel, BrainStatus } from "./types";

const model = (path: string, version?: string) =>
  ({ path, manifest: version ? { name: "Essai", version } : null, problems: [], warnings: [], missing: [], size: 0 }) as unknown as BrainModel;

test("retrouve le modèle choisi et son identifiant", () => {
  const status = { active: "b", models: [model("a", "1.0"), model("b", "2.0"), model("c")] } as unknown as BrainStatus;
  expect(modelId(primary(status)!)).toBe("Essai-2.0");
  expect(modelId(status.models[2])).toBe("");
  expect(primary({ ...status, active: "" })).toBeUndefined();
});

test("affiche une taille lisible", () => {
  expect(fileSize(0)).toMatch(/^0 (o|B)$/);
  expect(fileSize(14)).toMatch(/^14 (o|B)$/);
  expect(fileSize(5 * 1024 ** 3)).toMatch(/^5 (Go|GB)$/);
});
