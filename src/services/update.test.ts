import { expect, test } from "vitest";
import { notesIn } from "./update";

test("garde les notes dans la langue affichée", () => {
  const notes = "**Français**\r\n- Un\r\n\r\n**English**\r\n- One\r\n\r\nSHA-256 : `abc`\r\n";
  expect(notesIn("fr", notes)).toBe("- Un");
  expect(notesIn("en", notes)).toBe("- One");
  expect(notesIn("en", "- Seulement en français")).toBe("- Seulement en français");
  expect(notesIn("fr", "")).toBe("");
});
