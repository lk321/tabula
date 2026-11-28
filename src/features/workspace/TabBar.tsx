import { Circle, Code2, ListTree, Table2, X } from "lucide-react";

import { connectionIconClass } from "@/features/connections/connectionColor";
import { useConnection } from "@/lib/queries";
import { cn } from "@/lib/utils";

import { useTabs, type WorkspaceTab } from "./tabs";

const TAB_ICONS = { sql: Code2, data: Table2, structure: ListTree };

function TabIcon({ tab, tint }: { tab: WorkspaceTab; tint: string | undefined }) {
  const Icon = TAB_ICONS[tab.kind];
  return <Icon className={cn("size-3.5 shrink-0", tint ?? "text-muted-foreground")} />;
}

function TabItem({ tab, active }: { tab: WorkspaceTab; active: boolean }) {
  const { dispatch } = useTabs();
  const connection = useConnection(tab.connectionId);
  const production = connection.data?.production === true;

  return (
    <div
      role="tab"
      tabIndex={0}
      aria-selected={active}
      title={production ? `${tab.title} · Production` : tab.title}
      onClick={() => {
        dispatch({ type: "activate", id: tab.id });
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          dispatch({ type: "activate", id: tab.id });
        }
      }}
      onAuxClick={(event) => {
        if (event.button === 1) {
          event.preventDefault();
          dispatch({ type: "requestClose", id: tab.id });
        }
      }}
      className={cn(
        "border-border group flex max-w-48 shrink-0 cursor-pointer items-center gap-1.5 border-r px-2.5 text-[13px] select-none",
        active
          ? "bg-background text-foreground border-t-primary border-t-2"
          : "text-muted-foreground hover:bg-accent/50",
      )}
    >
      <TabIcon tab={tab} tint={connectionIconClass(connection.data)} />
      {tab.kind === "sql" && tab.tx?.info != null && (
        <Circle
          aria-label={tab.tx.info.state === "aborted" ? "Rollback required" : "Open transaction"}
          className={cn(
            "size-2 shrink-0 fill-current",
            tab.tx.info.state === "aborted" ? "text-destructive" : "text-amber-500",
          )}
        />
      )}
      <span className="truncate">{tab.title}</span>
      {tab.kind === "sql" && tab.dirty && (
        <Circle
          aria-label="Unsaved changes"
          className="text-muted-foreground size-2 shrink-0 fill-current"
        />
      )}
      <button
        type="button"
        aria-label={`Close ${tab.title}`}
        onClick={(event) => {
          event.stopPropagation();
          dispatch({ type: "requestClose", id: tab.id });
        }}
        className="hover:bg-accent rounded-sm p-0.5 opacity-60 hover:opacity-100"
      >
        <X className="size-3" />
      </button>
    </div>
  );
}

export function TabBar() {
  const { state } = useTabs();
  const { tabs, activeId } = state;

  return (
    <div
      role="tablist"
      className="bg-sidebar border-border flex h-8 shrink-0 [scrollbar-width:none] overflow-x-auto border-b"
    >
      {tabs.map((tab) => (
        <TabItem key={tab.id} tab={tab} active={tab.id === activeId} />
      ))}
    </div>
  );
}
