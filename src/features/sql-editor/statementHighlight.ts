import {
  Decoration,
  EditorView,
  ViewPlugin,
  type DecorationSet,
  type ViewUpdate,
} from "@uiw/react-codemirror";

import { statementAt, type Statement } from "./statements";

export type StatementLocator = (text: string, pos: number) => Statement | null;

const activeStatement = Decoration.mark({ class: "cm-active-statement" });

function buildDecorations(view: EditorView, locate: StatementLocator): DecorationSet {
  const { from, to } = view.state.selection.main;
  if (from !== to) return Decoration.none;
  const statement = locate(view.state.doc.toString(), from);
  if (!statement) return Decoration.none;
  return Decoration.set([activeStatement.range(statement.from, statement.to)]);
}

function highlightPlugin(locate: StatementLocator) {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;

      constructor(view: EditorView) {
        this.decorations = buildDecorations(view, locate);
      }

      update(update: ViewUpdate) {
        if (update.docChanged || update.selectionSet) {
          this.decorations = buildDecorations(update.view, locate);
        }
      }
    },
    { decorations: (plugin) => plugin.decorations },
  );
}

const highlightTheme = EditorView.baseTheme({
  ".cm-active-statement": {
    backgroundColor: "color-mix(in oklch, var(--accent) 55%, transparent)",
  },
});

export function createStatementHighlight(locate: StatementLocator) {
  return [highlightPlugin(locate), highlightTheme];
}

export const statementHighlight = createStatementHighlight(statementAt);
