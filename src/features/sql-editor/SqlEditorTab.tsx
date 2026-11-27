import type { SqlEditorTabState } from "@/features/workspace/tabs";

export function SqlEditorTab({ tab }: { tab: SqlEditorTabState }) {
  return <div className="text-muted-foreground p-4 text-sm">{tab.title}</div>;
}
