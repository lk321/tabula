import type { DataViewTabState } from "@/features/workspace/tabs";

export function DataViewTab({ tab }: { tab: DataViewTabState }) {
  return <div className="text-muted-foreground p-4 text-sm">{tab.title}</div>;
}
