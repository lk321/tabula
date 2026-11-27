import { cn } from "@/lib/utils";

export function Kbd({ keys, className }: { keys: readonly string[]; className?: string }) {
  return (
    <span className={cn("inline-flex items-center gap-1", className)}>
      {keys.map((key) => (
        <kbd
          key={key}
          className="border-border bg-muted/60 text-muted-foreground inline-flex h-5 min-w-5 items-center justify-center rounded-[4px] border border-b-2 px-1 font-sans text-[11px] leading-none font-medium"
        >
          {key}
        </kbd>
      ))}
    </span>
  );
}
