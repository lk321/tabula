export const INDENT_PX = 16;
export const BASE_PADDING_PX = 6;
const GUIDE_OFFSET_PX = 14;

export function rowPadding(level: number): number {
  return BASE_PADDING_PX + level * INDENT_PX;
}

export function guideOffsets(level: number): number[] {
  return Array.from({ length: level }, (_, index) => rowPadding(index) + GUIDE_OFFSET_PX);
}
