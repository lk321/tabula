import { useEffect, useReducer } from "react";

interface PaletteState {
  open: boolean;
  term: string;
}

type PaletteAction = { type: "toggle" } | { type: "close" } | { type: "term"; term: string };

function paletteReducer(state: PaletteState, action: PaletteAction): PaletteState {
  switch (action.type) {
    case "toggle":
      return { open: !state.open, term: "" };
    case "close":
      return { open: false, term: "" };
    case "term":
      return { ...state, term: action.term };
  }
}

function isPaletteShortcut(event: KeyboardEvent): boolean {
  if (!(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey) return false;
  const key = event.key.toLowerCase();
  return key === "p" || key === "k";
}

export function usePaletteState() {
  const [state, dispatch] = useReducer(paletteReducer, { open: false, term: "" });
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (!isPaletteShortcut(event)) return;
      event.preventDefault();
      dispatch({ type: "toggle" });
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, []);
  return { ...state, dispatch };
}
