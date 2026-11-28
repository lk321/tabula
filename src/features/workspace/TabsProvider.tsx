import { useReducer, type ReactNode } from "react";

import { initialTabsState, TabsContext, tabsReducer, type TabsState } from "./tabs";

export function TabsProvider({
  children,
  initialState = initialTabsState,
}: {
  children: ReactNode;
  initialState?: TabsState;
}) {
  const [state, dispatch] = useReducer(tabsReducer, initialState);
  return <TabsContext value={{ state, dispatch }}>{children}</TabsContext>;
}
