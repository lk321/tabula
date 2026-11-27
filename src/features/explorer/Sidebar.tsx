import { ChevronsDownUp, Plus } from "lucide-react";
import { useDeferredValue, useEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { shortcutLabel } from "@/features/commands/registry";
import { registerUiAction } from "@/features/commands/uiActions";
import { FilteredExplorer } from "@/features/explorer/FilteredExplorer";
import { FilterInput } from "@/features/explorer/FilterInput";
import { ObjectExplorer } from "@/features/explorer/ObjectExplorer";
import { firstTreeRow } from "@/features/explorer/treeKeyboard";
import { normalizeTerm } from "@/lib/match";
import type { ConnectionConfig } from "@/types/ipc";

interface SidebarProps {
  onNewConnection: () => void;
  onEditConnection: (connection: ConnectionConfig) => void;
  onOpenPalette: () => void;
}

export function Sidebar({ onNewConnection, onEditConnection, onOpenPalette }: SidebarProps) {
  const [term, setTerm] = useState("");
  const [treeKey, setTreeKey] = useState(0);
  const deferredTerm = useDeferredValue(term);
  const normalizedTerm = normalizeTerm(deferredTerm);
  const inputRef = useRef<HTMLInputElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const searchLabel = shortcutLabel("view.search");

  useEffect(() => {
    const unregisterCollapse = registerUiAction("collapseAll", () => {
      setTreeKey((value) => value + 1);
    });
    const unregisterFocus = registerUiAction("focusFilter", () => {
      inputRef.current?.focus();
      inputRef.current?.select();
    });
    return () => {
      unregisterCollapse();
      unregisterFocus();
    };
  }, []);

  return (
    <div ref={rootRef} className="flex h-full flex-col">
      <div className="border-border flex h-8 shrink-0 items-center justify-between border-b pr-1 pl-3">
        <span className="text-[13px] font-semibold">Tabula</span>
        <div className="flex items-center gap-0.5">
          <Button
            variant="ghost"
            size="xs"
            className="text-muted-foreground px-1 text-[11px]"
            aria-label="Search all objects"
            title={`Search all objects (${searchLabel})`}
            onClick={onOpenPalette}
          >
            {searchLabel}
          </Button>
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label="Collapse all"
            title="Collapse all"
            onClick={() => {
              setTreeKey((value) => value + 1);
            }}
          >
            <ChevronsDownUp />
          </Button>
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label="New connection"
            title="New connection"
            onClick={onNewConnection}
          >
            <Plus />
          </Button>
        </div>
      </div>
      <FilterInput
        value={term}
        onChange={setTerm}
        inputRef={inputRef}
        onArrowDown={() => {
          firstTreeRow(rootRef.current);
        }}
      />
      {normalizedTerm === "" ? (
        <ObjectExplorer key={treeKey} onEditConnection={onEditConnection} />
      ) : (
        <FilteredExplorer
          key={treeKey}
          normalizedTerm={normalizedTerm}
          onEditConnection={onEditConnection}
        />
      )}
    </div>
  );
}
