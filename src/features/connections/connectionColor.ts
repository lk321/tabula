import type { ConnectionColor } from "@/types/ipc";

export const COLOR_ICON_CLASSES: Record<ConnectionColor, string> = {
  blue: "text-blue-400",
  green: "text-green-400",
  yellow: "text-yellow-400",
  orange: "text-orange-400",
  purple: "text-purple-400",
  pink: "text-pink-400",
  teal: "text-teal-400",
  gray: "text-gray-400",
};

export const COLOR_SWATCH_CLASSES: Record<ConnectionColor, string> = {
  blue: "bg-blue-400",
  green: "bg-green-400",
  yellow: "bg-yellow-400",
  orange: "bg-orange-400",
  purple: "bg-purple-400",
  pink: "bg-pink-400",
  teal: "bg-teal-400",
  gray: "bg-gray-400",
};

export const PRODUCTION_ICON_CLASS = "text-red-500";

interface Tinted {
  production?: boolean;
  color?: ConnectionColor | null;
}

export function connectionIconClass(connection: Tinted | null | undefined): string | undefined {
  if (!connection) return undefined;
  if (connection.production === true) return PRODUCTION_ICON_CLASS;
  return connection.color ? COLOR_ICON_CLASSES[connection.color] : undefined;
}
