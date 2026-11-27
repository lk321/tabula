import { ChevronRight, Loader2, type LucideIcon } from "lucide-react";
import type { ComponentProps, ReactNode } from "react";

import { HighlightedText } from "@/components/HighlightedText";
import { errorMessage } from "@/lib/ipc";
import { cn } from "@/lib/utils";

const INDENT_PX = 16;
const BASE_PADDING_PX = 4;

function indent(level: number) {
  return { paddingLeft: BASE_PADDING_PX + level * INDENT_PX };
}

interface TreeRowProps extends Omit<ComponentProps<"button">, "children"> {
  level: number;
  icon: LucideIcon;
  label: string;
  expanded?: boolean;
  dimmed?: boolean;
  trailing?: string;
  iconClassName?: string;
  highlight?: string;
  leading?: ReactNode;
  badge?: string;
}

export function TreeRow({
  level,
  icon: Icon,
  label,
  expanded,
  dimmed = false,
  trailing,
  iconClassName,
  highlight,
  leading,
  badge,
  className,
  ...props
}: TreeRowProps) {
  return (
    <button
      type="button"
      role="treeitem"
      aria-selected={false}
      aria-level={level + 1}
      aria-expanded={expanded}
      data-tree-row=""
      data-level={level}
      style={indent(level)}
      className={cn(
        "hover:bg-accent focus-visible:bg-accent flex h-6 w-full items-center gap-1 pr-2 text-left text-[13px] outline-none",
        dimmed && "text-muted-foreground",
        className,
      )}
      {...props}
    >
      <ChevronRight
        className={cn(
          "size-3 shrink-0 transition-transform",
          expanded === undefined && "invisible",
          expanded && "rotate-90",
        )}
      />
      <span className="relative flex shrink-0">
        <Icon className={cn("size-3.5", iconClassName)} />
        {leading !== undefined && (
          <span className="absolute -right-0.5 -bottom-0.5 flex">{leading}</span>
        )}
      </span>
      <span className="truncate">
        {highlight ? <HighlightedText text={label} normalizedTerm={highlight} /> : label}
      </span>
      {badge !== undefined && (
        <span className="shrink-0 rounded-sm bg-red-500/15 px-1 text-[10px] leading-4 font-semibold text-red-400">
          {badge}
        </span>
      )}
      {trailing !== undefined && (
        <span className="text-muted-foreground ml-auto shrink-0 text-xs">{trailing}</span>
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
      <div style={indent(level)} className="flex h-6 items-center pl-5">
        <Loader2 className="text-muted-foreground size-3 animate-spin" />
      </div>
    );
  }
  if (error !== null && error !== undefined) {
    const message = errorMessage(error);
    return (
      <div style={indent(level)} className="text-destructive flex min-h-6 items-center gap-2 pr-2">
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
