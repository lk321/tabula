export const INDENT_PX = 16;
export const BASE_PADDING_PX = 2;

export function rowPadding(level: number): number {
  return BASE_PADDING_PX + level * INDENT_PX;
}
