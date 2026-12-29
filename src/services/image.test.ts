import { expect, test } from "vitest";
import { fit, pictureUrl } from "./image";

test("réduit les grandes images sans les déformer", () => {
  expect(fit(3136, 1568)).toEqual({ width: 1568, height: 784 });
  expect(fit(1000, 4000)).toEqual({ width: 392, height: 1568 });
  expect(fit(640, 480)).toEqual({ width: 640, height: 480 });
  expect(fit(20_000, 1)).toEqual({ width: 1568, height: 1 });
});

test("affiche une image enregistrée", () => {
  expect(pictureUrl({ media_type: "image/png", data: "AAAA" })).toBe("data:image/png;base64,AAAA");
});
