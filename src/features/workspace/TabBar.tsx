import { useEffect } from "react";
import { Code2, Table2, X } from "lucide-react";

import { cn } from "@/lib/utils";

import { useTabs, type WorkspaceTab } from "./tabs";

function TabIcon({ tab }: { tab: WorkspaceTab }) {
  const Icon = tab.kind === "sql" ? Code2 : Table2;
  return <Icon className="text-muted-foreground size-3.5 shrink-0" />;
}

export function TabBar() {
  const { state, dispatch } = useTabs();
  const { tabs, activeId } = state;

  useEffect(() => {
    if (activeId === null) return;
    function onKeyDown(event: KeyboardEvent) {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "w" && activeId) {
        event.preventDefault();
        dispatch({ type: "close", id: activeId });
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [activeId, dispatch]);

  return (
    <div
      role="tablist"
      className="bg-sidebar border-border flex h-8 shrink-0 [scrollbar-width:none] overflow-x-auto border-b"
    >
      {tabs.map((tab) => {
        const active = tab.id === activeId;
        return (
          <div
            key={tab.id}
            role="tab"
            tabIndex={0}
            aria-selected={active}
            title={tab.title}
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
                dispatch({ type: "close", id: tab.id });
              }
            }}
            className={cn(
              "border-border group flex max-w-48 shrink-0 cursor-pointer items-center gap-1.5 border-r px-2.5 text-[13px] select-none",
              active
                ? "bg-background text-foreground border-t-primary border-t-2"
                : "text-muted-foreground hover:bg-accent/50",
            )}
          >
            <TabIcon tab={tab} />
            <span className="truncate">{tab.title}</span>
            <button
              type="button"
              aria-label={`Close ${tab.title}`}
              onClick={(event) => {
                event.stopPropagation();
                dispatch({ type: "close", id: tab.id });
              }}
              className="hover:bg-accent rounded-sm p-0.5 opacity-60 hover:opacity-100"
            >
              <X className="size-3" />
            </button>
          </div>
        );
      })}
    </div>
  );
}
