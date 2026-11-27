import { Search, X } from "lucide-react";
import { useEffect, type KeyboardEvent, type RefObject } from "react";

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
    <div className="border-border relative flex h-10 shrink-0 items-center border-b px-3">
      <Search className="text-muted-foreground pointer-events-none absolute left-5 size-4" />
      <input
        ref={inputRef}
        value={value}
        placeholder="Search connections, databases, tables…"
        aria-label="Filter loaded items"
        className="placeholder:text-muted-foreground h-full w-full min-w-0 bg-transparent pr-7 pl-7 text-[13px] outline-none"
        onChange={(event) => {
          onChange(event.target.value);
        }}
        onKeyDown={onKeyDown}
      />
      {value !== "" && (
        <button
          type="button"
          aria-label="Clear filter"
          className="text-muted-foreground hover:text-foreground absolute right-5"
          onClick={() => {
            onChange("");
            inputRef.current?.focus();
          }}
        >
          <X className="size-4" />
        </button>
      )}
    </div>
  );
}
