import { Ban } from "lucide-react";

import { cn } from "@/lib/utils";
import { CONNECTION_COLORS, type ConnectionColor } from "@/types/ipc";

import { COLOR_SWATCH_CLASSES } from "./connectionColor";

interface ColorPickerProps {
  value: ConnectionColor | null;
  onChange: (color: ConnectionColor | null) => void;
}

const SWATCH = "size-5 rounded-full border focus-visible:ring-2 focus-visible:outline-none";

export function ColorPicker({ value, onChange }: ColorPickerProps) {
  return (
    <div role="radiogroup" aria-label="Connection colour" className="flex items-center gap-1.5">
      <button
        type="button"
        role="radio"
        aria-checked={value === null}
        aria-label="No colour"
        onClick={() => {
          onChange(null);
        }}
        className={cn(
          SWATCH,
          "text-muted-foreground flex items-center justify-center",
          value === null && "ring-foreground ring-2",
        )}
      >
        <Ban className="size-3" />
      </button>
      {CONNECTION_COLORS.map((color) => (
        <button
          key={color}
          type="button"
          role="radio"
          aria-checked={value === color}
          aria-label={color}
          title={color}
          onClick={() => {
            onChange(color);
          }}
          className={cn(
            SWATCH,
            COLOR_SWATCH_CLASSES[color],
            value === color && "ring-foreground ring-2 ring-offset-1",
          )}
        />
      ))}
    </div>
  );
}
