import { ChevronRight, Loader2, type LucideIcon } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";

import { HighlightedText } from "@/components/HighlightedText";
import { errorMessage } from "@/lib/ipc";
import { cn } from "@/lib/utils";

import { useRowSelected, treeSelection } from "./selectionStore";
import { guideOffsets, rowPadding } from "./treeLayout";

function indent(level: number) {
  return { paddingLeft: rowPadding(level) };
}

interface TreeRowProps extends Omit<ComponentProps<"button">, "children"> {
  rowId: string;
  level: number;
  icon: LucideIcon;
  label: string;
  expanded?: boolean;
  dimmed?: boolean;
  trailing?: string;
  trailingOnHover?: boolean;
  emphasis?: boolean;
  iconClassName?: string;
  highlight?: string;
  leading?: ReactNode;
}

export function TreeRow({
  rowId,
  level,
  icon: Icon,
  label,
  expanded,
  dimmed = false,
  trailing,
  trailingOnHover = false,
  emphasis = false,
  iconClassName,
  highlight,
  leading,
  className,
  onClick,
  onFocus,
  ...props
}: TreeRowProps) {
  const selected = useRowSelected(rowId);
  return (
    <button
      type="button"
      role="treeitem"
      aria-selected={selected}
      data-selected={selected ? "" : undefined}
      aria-level={level + 1}
      aria-expanded={expanded}
      data-tree-row=""
      data-level={level}
      title={label}
      style={indent(level)}
      className={cn(
        "group hover:bg-accent/50 focus-visible:bg-accent data-[selected]:bg-accent relative mx-1.5 flex h-7 w-[calc(100%-0.75rem)] items-center gap-1 rounded-md pr-2 text-left text-[13px] outline-none",
        emphasis ? "text-foreground font-medium" : "text-foreground/80",
        dimmed && "text-muted-foreground",
        className,
      )}
      {...props}
      onClick={(event) => {
        treeSelection.select(rowId);
        onClick?.(event);
      }}
      onFocus={(event) => {
        treeSelection.select(rowId);
        onFocus?.(event);
      }}
    >
      {guideOffsets(level).map((offset) => (
        <span
          key={offset}
          aria-hidden
          className="bg-border pointer-events-none absolute inset-y-0 w-px"
          style={{ left: offset }}
        />
      ))}
      <ChevronRight
        className={cn(
          "text-muted-foreground size-3 shrink-0 transition-transform",
          expanded === undefined && "invisible",
          expanded && "rotate-90",
        )}
      />
      <span className="relative flex shrink-0">
        <Icon className={cn("text-muted-foreground size-4", iconClassName)} />
        {leading !== undefined && (
          <span className="absolute -right-0.5 -bottom-0.5 flex">{leading}</span>
        )}
      </span>
      <span className="truncate">
        {highlight ? <HighlightedText text={label} normalizedTerm={highlight} /> : label}
      </span>
      {trailing !== undefined && (
        <span
          className={cn(
            "text-muted-foreground ml-auto shrink-0 pl-2 text-[11px]",
            trailingOnHover && "opacity-0 transition-opacity group-hover:opacity-100",
          )}
        >
          {trailing}
        </span>
      )}
    </button>
  );
}

interface TreeStatusProps {
  level: number;
  loading: boolean;
  error: unknown;
  onRetry: () => void;
}

export function TreeStatus({ level, loading, error, onRetry }: TreeStatusProps) {
  if (loading) {
    return (
      <div style={indent(level)} className="mx-1.5 flex h-7 items-center pl-5">
        <Loader2 className="text-muted-foreground size-3.5 animate-spin" />
      </div>
    );
  }
  if (error !== null && error !== undefined) {
    const message = errorMessage(error);
    return (
      <div
        style={indent(level)}
        className="text-destructive mx-1.5 flex min-h-7 items-center gap-2 pr-2"
      >
        <span className="truncate pl-4 text-xs" title={message}>
          {message}
        </span>
        <button
          type="button"
          onClick={onRetry}
          className="text-foreground hover:bg-accent shrink-0 rounded-sm px-1 text-xs underline"
        >
          Retry
        </button>
      </div>
    );
  }
  return null;
}
