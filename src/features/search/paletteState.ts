export type PaletteMode = "search" | "commands" | "pickConnection";

export const COMMAND_PREFIX = ">";

export interface PaletteState {
  open: boolean;
  mode: PaletteMode;
  term: string;
}

export type PaletteAction =
  { type: "open"; mode: PaletteMode } | { type: "close" } | { type: "term"; term: string };

export const initialPaletteState: PaletteState = { open: false, mode: "search", term: "" };

export function modeFromInput(term: string, current: PaletteMode): PaletteMode {
  if (current === "pickConnection") return current;
  return term.startsWith(COMMAND_PREFIX) ? "commands" : "search";
}

export function commandQuery(term: string): string {
  return term.startsWith(COMMAND_PREFIX) ? term.slice(COMMAND_PREFIX.length) : term;
}

export function paletteReducer(state: PaletteState, action: PaletteAction): PaletteState {
  switch (action.type) {
    case "open":
      return {
        open: true,
        mode: action.mode,
        term: action.mode === "commands" ? COMMAND_PREFIX : "",
      };
    case "close":
      return { open: false, mode: "search", term: "" };
    case "term":
      return { ...state, mode: modeFromInput(action.term, state.mode), term: action.term };
  }
}
