import { useEffect } from "react";
import { usePanelRef } from "react-resizable-panels";

import { registerUiAction } from "./uiActions";

export function useSidebarPanel() {
  const panelRef = usePanelRef();
  useEffect(() => {
    const unregisterToggle = registerUiAction("toggleSidebar", () => {
      const panel = panelRef.current;
      if (!panel) return;
      if (panel.isCollapsed()) panel.expand();
      else panel.collapse();
    });
    const unregisterExpand = registerUiAction("expandSidebar", () => {
      const panel = panelRef.current;
      if (panel?.isCollapsed() === true) panel.expand();
    });
    return () => {
      unregisterToggle();
      unregisterExpand();
    };
  }, [panelRef]);
  return panelRef;
}
