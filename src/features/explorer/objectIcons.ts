import {
  Cog,
  Columns3,
  Database,
  Eye,
  FileCode2,
  KeyRound,
  Layers,
  ScrollText,
  Server,
  SquareFunction,
  Table,
  Table2,
  Workflow,
} from "lucide-react";

export const PRIMARY_KEY_CLASS = "text-amber-400/80";

export const OBJECT_ICONS = {
  table: Table2,
  view: Eye,
  procedure: Workflow,
  function: SquareFunction,
};

export const TREE_ICONS = {
  connection: Server,
  database: Database,
  tablesGroup: Table,
  viewsGroup: Layers,
  routinesGroup: Cog,
  savedGroup: ScrollText,
  savedQuery: FileCode2,
  column: Columns3,
  primaryKey: KeyRound,
};
