import { describe, expect, it } from "vitest";
import { parseCoords } from "./CoordsDialog";

describe("parseCoords", () => {
  it("coords_dialog_parses", () => {
    expect(parseCoords("bus_1, 10, 20\nbus_2 30 40\n\n650 10 20\n  b3 ,5.5,-6 ")).toEqual({
      coords: { bus_1: [10, 20], bus_2: [30, 40], "650": [10, 20], b3: [5.5, -6] },
    });
  });
  it("keeps a __proto__ id, rejects an empty one, ignores a trailing separator", () => {
    const r = parseCoords("__proto__ 1 2\nbus_1, 10, 20,");
    expect("coords" in r && Object.keys(r.coords)).toEqual(["__proto__", "bus_1"]);
    expect("coords" in r && r.coords.bus_1).toEqual([10, 20]);
    expect(parseCoords(",10,20")).toEqual({ error: "line 1: expected `id x y`" });
  });
  it("reports a bad line by number", () => {
    expect(parseCoords("a 1 2\nb 1")).toEqual({ error: "line 2: expected `id x y`" });
    expect(parseCoords("a 1 2\n\nb x 3")).toEqual({ error: "line 3: x is not a number" });
    expect(parseCoords("")).toEqual({ error: "no coordinates" });
  });
});
