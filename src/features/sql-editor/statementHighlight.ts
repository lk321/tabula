import {
  Decoration,
  EditorView,
  ViewPlugin,
  type DecorationSet,
  type ViewUpdate,
} from "@uiw/react-codemirror";

import { statementAt } from "./statements";

const activeStatement = Decoration.mark({ class: "cm-active-statement" });

function buildDecorations(view: EditorView): DecorationSet {
  const { from, to } = view.state.selection.main;
  if (from !== to) return Decoration.none;
  const statement = statementAt(view.state.doc.toString(), from);
  if (!statement) return Decoration.none;
  return Decoration.set([activeStatement.range(statement.from, statement.to)]);
}

const highlightPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;

    constructor(view: EditorView) {
      this.decorations = buildDecorations(view);
    }

    update(update: ViewUpdate) {
      if (update.docChanged || update.selectionSet) {
        this.decorations = buildDecorations(update.view);
      }
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

const highlightTheme = EditorView.baseTheme({
  ".cm-active-statement": {
    backgroundColor: "color-mix(in oklch, var(--accent) 55%, transparent)",
  },
});

export const statementHighlight = [highlightPlugin, highlightTheme];
