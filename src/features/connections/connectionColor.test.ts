import { describe, expect, it } from "vitest";

import { CONNECTION_COLORS } from "@/types/ipc";

import {
  COLOR_ICON_CLASSES,
  COLOR_SWATCH_CLASSES,
  connectionIconClass,
  PRODUCTION_ICON_CLASS,
} from "./connectionColor";

describe("connectionIconClass", () => {
  it("returns nothing without a connection, colour or production flag", () => {
    expect(connectionIconClass(null)).toBeUndefined();
    expect(connectionIconClass(undefined)).toBeUndefined();
    expect(connectionIconClass({ production: false, color: null })).toBeUndefined();
    expect(connectionIconClass({})).toBeUndefined();
  });

  it("tints with the chosen colour", () => {
    expect(connectionIconClass({ production: false, color: "teal" })).toBe("text-teal-400");
    expect(connectionIconClass({ color: "purple" })).toBe(COLOR_ICON_CLASSES.purple);
  });

  it("lets production win over any colour", () => {
    for (const color of CONNECTION_COLORS) {
      expect(connectionIconClass({ production: true, color })).toBe(PRODUCTION_ICON_CLASS);
    }
  });

  it("covers exactly the eight presets and never red", () => {
    expect(CONNECTION_COLORS).toHaveLength(8);
    expect(Object.keys(COLOR_ICON_CLASSES).sort()).toEqual([...CONNECTION_COLORS].sort());
    expect(Object.keys(COLOR_SWATCH_CLASSES).sort()).toEqual([...CONNECTION_COLORS].sort());
    expect(Object.values(COLOR_ICON_CLASSES).some((value) => value.includes("red"))).toBe(false);
  });
});
