import { matchRange } from "@/lib/match";

interface HighlightedTextProps {
  text: string;
  normalizedTerm: string;
}

export function HighlightedText({ text, normalizedTerm }: HighlightedTextProps) {
  const range = matchRange(text, normalizedTerm);
  if (!range) return <>{text}</>;
  return (
    <>
      {text.slice(0, range.start)}
      <mark className="rounded-[2px] bg-amber-400/25 text-inherit">
        {text.slice(range.start, range.end)}
      </mark>
      {text.slice(range.end)}
    </>
  );
}
