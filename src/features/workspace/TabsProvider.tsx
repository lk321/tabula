import { useReducer, type ReactNode } from "react";

import { initialTabsState, TabsContext, tabsReducer } from "./tabs";

export function TabsProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(tabsReducer, initialTabsState);
  return <TabsContext value={{ state, dispatch }}>{children}</TabsContext>;
}
