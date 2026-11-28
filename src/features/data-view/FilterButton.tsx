import { ListFilter } from "lucide-react";

import { Button } from "@/components/ui/button";

interface FilterButtonProps {
  count: number;
  open: boolean;
  onToggle: () => void;
}

export function FilterButton({ count, open, onToggle }: FilterButtonProps) {
  return (
    <Button
      variant={open ? "secondary" : "ghost"}
      size="sm"
      className="h-7 gap-1.5"
      aria-expanded={open}
      onClick={onToggle}
    >
      <ListFilter className="size-3.5" />
      Filter
      {count > 0 && (
        <span className="bg-primary text-primary-foreground flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[10px] leading-none font-medium tabular-nums">
          {count}
        </span>
      )}
    </Button>
  );
}
