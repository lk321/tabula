export interface MatchRange {
  start: number;
  end: number;
}

export function normalizeTerm(term: string): string {
  return term.trim().toLocaleLowerCase();
}

export function matchRange(text: string, normalizedTerm: string): MatchRange | null {
  if (normalizedTerm === "") return null;
  const start = text.toLocaleLowerCase().indexOf(normalizedTerm);
  return start === -1 ? null : { start, end: start + normalizedTerm.length };
}

export function matchScore(text: string, normalizedTerm: string): number {
  const lower = text.toLocaleLowerCase();
  if (lower === normalizedTerm) return 0;
  if (lower.startsWith(normalizedTerm)) return 1;
  return lower.includes(normalizedTerm) ? 2 : Number.POSITIVE_INFINITY;
}
