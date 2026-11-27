import { describe, expect, it } from "vitest";

import {
  commandQuery,
  initialPaletteState,
  modeFromInput,
  paletteReducer,
} from "@/features/search/paletteState";

describe("modeFromInput", () => {
  it("switches to commands when the input starts with >", () => {
    expect(modeFromInput(">", "search")).toBe("commands");
    expect(modeFromInput(">close", "search")).toBe("commands");
  });

  it("returns to search when the > is deleted", () => {
    expect(modeFromInput("", "commands")).toBe("search");
    expect(modeFromInput("close", "commands")).toBe("search");
  });

  it("does not switch on a > that is not the first character", () => {
    expect(modeFromInput("a>", "search")).toBe("search");
  });

  it("keeps pickConnection regardless of the input", () => {
    expect(modeFromInput(">x", "pickConnection")).toBe("pickConnection");
    expect(modeFromInput("", "pickConnection")).toBe("pickConnection");
  });
});

describe("commandQuery", () => {
  it("strips the prefix", () => {
    expect(commandQuery(">close")).toBe("close");
    expect(commandQuery("close")).toBe("close");
  });
});

describe("paletteReducer", () => {
  it("opens commands mode with the > prefix", () => {
    const state = paletteReducer(initialPaletteState, { type: "open", mode: "commands" });
    expect(state).toEqual({ open: true, mode: "commands", term: ">" });
  });

  it("opens search and pickConnection with an empty term", () => {
    expect(paletteReducer(initialPaletteState, { type: "open", mode: "search" }).term).toBe("");
    expect(paletteReducer(initialPaletteState, { type: "open", mode: "pickConnection" }).mode).toBe(
      "pickConnection",
    );
  });

  it("switches mode as the term changes and resets on close", () => {
    const opened = paletteReducer(initialPaletteState, { type: "open", mode: "search" });
    const typed = paletteReducer(opened, { type: "term", term: ">" });
    expect(typed.mode).toBe("commands");
    const deleted = paletteReducer(typed, { type: "term", term: "" });
    expect(deleted.mode).toBe("search");
    expect(paletteReducer(deleted, { type: "close" })).toEqual(initialPaletteState);
  });
});
