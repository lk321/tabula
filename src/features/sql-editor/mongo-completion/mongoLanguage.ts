import { acceptCompletion } from "@codemirror/autocomplete";
import { javascript, javascriptLanguage } from "@codemirror/lang-javascript";
import { Prec, type Extension } from "@codemirror/state";
import { keymap } from "@codemirror/view";

import { mongoCompletionSource, type MongoSourceOptions } from "./mongoSource";

export function mongoLanguage(options: MongoSourceOptions): Extension {
  return [
    javascript(),
    javascriptLanguage.data.of({ autocomplete: mongoCompletionSource(options) }),
    Prec.highest(keymap.of([{ key: "Tab", run: acceptCompletion }])),
  ];
}
