import type { ReactNode } from "react";

import { ScrollArea } from "@/components/ui/scroll-area";

import { handleTreeKeyDown } from "./treeKeyboard";

export function TreeContainer({ children }: { children: ReactNode }) {
  return (
    <ScrollArea className="min-h-0 flex-1 [&_[data-slot=scroll-area-viewport]>div]:!block">
      <div role="tree" className="py-2" onKeyDown={handleTreeKeyDown}>
        {children}
      </div>
    </ScrollArea>
  );
}
