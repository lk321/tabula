import type { ObjectRef, RowQuery } from "@/types/ipc";

import { FilterButton } from "./FilterButton";
import { FilterChips } from "./FilterChips";
import { RowCount } from "./RowCount";
import { activeFilterCount } from "./rowFilter";

interface SqlFilterGroupProps {
  connectionId: string;
  object: ObjectRef;
  query: RowQuery;
  panelOpen: boolean;
  onPanelOpen: (open: boolean | ((current: boolean) => boolean)) => void;
  onChange: (query: RowQuery) => void;
}

export function SqlFilterGroup({
  connectionId,
  object,
  query,
  panelOpen,
  onPanelOpen,
  onChange,
}: SqlFilterGroupProps) {
  return (
    <>
      <FilterButton
        count={activeFilterCount(query)}
        open={panelOpen}
        onToggle={() => {
          onPanelOpen((open) => !open);
        }}
      />
      <RowCount connectionId={connectionId} object={object} query={{ ...query, sort: [] }} />
      <FilterChips
        query={query}
        onOpen={() => {
          onPanelOpen(true);
        }}
        onRemoveFilter={(index) => {
          onChange({
            ...query,
            filters: query.filters.filter((_, position) => position !== index),
          });
        }}
        onRemoveWhere={() => {
          onChange({ ...query, rawWhere: null });
        }}
      />
    </>
  );
}
