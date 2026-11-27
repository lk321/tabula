import { Search, X } from "lucide-react";
import { useEffect, type KeyboardEvent, type RefObject } from "react";

import { Input } from "@/components/ui/input";

interface FilterInputProps {
  value: string;
  onChange: (value: string) => void;
  inputRef: RefObject<HTMLInputElement | null>;
  onArrowDown: () => void;
}

function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable;
}

function useSlashFocus(inputRef: RefObject<HTMLInputElement | null>) {
  useEffect(() => {
    function onKeyDown(event: globalThis.KeyboardEvent) {
      if (event.key !== "/" || event.metaKey || event.ctrlKey || event.altKey) return;
      if (isTypingTarget(event.target)) return;
      event.preventDefault();
      inputRef.current?.focus();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [inputRef]);
}

export function FilterInput({ value, onChange, inputRef, onArrowDown }: FilterInputProps) {
  useSlashFocus(inputRef);

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Escape") {
      event.preventDefault();
      if (value === "") event.currentTarget.blur();
      else onChange("");
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      onArrowDown();
    }
  }

  return (
    <div className="border-border relative shrink-0 border-b px-2 py-1.5">
      <Search className="text-muted-foreground pointer-events-none absolute top-1/2 left-4 size-3.5 -translate-y-1/2" />
      <Input
        ref={inputRef}
        value={value}
        placeholder="Filter loaded items…"
        aria-label="Filter loaded items"
        className="h-6 pr-6 pl-6 text-[13px]"
        onChange={(event) => {
          onChange(event.target.value);
        }}
        onKeyDown={onKeyDown}
      />
      {value !== "" && (
        <button
          type="button"
          aria-label="Clear filter"
          className="text-muted-foreground hover:text-foreground absolute top-1/2 right-3.5 -translate-y-1/2"
          onClick={() => {
            onChange("");
            inputRef.current?.focus();
          }}
        >
          <X className="size-3.5" />
        </button>
      )}
    </div>
  );
}
