import { useRef, useState } from "react";
import { toast } from "sonner";

import { isDirty, useTabs, type SqlEditorTabState } from "@/features/workspace/tabs";
import { errorMessage } from "@/lib/ipc";
import { useSavedQueriesQuery } from "@/lib/queries";

import { DeleteSavedDialog } from "./DeleteSavedDialog";
import { NameDialog } from "./NameDialog";
import {
  useDeleteSavedQuery,
  useRenameSavedQuery,
  useSaveSavedQuery,
} from "./useSavedQueryMutations";

type DialogMode = "save" | "saveAs" | "rename";

const DIALOG_TEXT: Record<DialogMode, { title: string; submit: string }> = {
  save: { title: "Save query", submit: "Save" },
  saveAs: { title: "Save query as", submit: "Save" },
  rename: { title: "Rename saved query", submit: "Rename" },
};

export function useSavedQueryActions(tab: SqlEditorTabState, getText: () => string) {
  const { dispatch } = useTabs();
  const saved = useSavedQueriesQuery().data;
  const [mode, setMode] = useState<DialogMode | null>(null);
  const [deleting, setDeleting] = useState(false);
  const inFlight = useRef(false);
  const save = useSaveSavedQuery();
  const rename = useRenameSavedQuery();
  const remove = useDeleteSavedQuery();
  const current = saved?.find((query) => query.id === tab.savedQueryId) ?? null;

  function persist(id: string, name: string) {
    if (inFlight.current) return;
    inFlight.current = true;
    save.mutate(
      {
        id,
        connectionId: tab.connectionId,
        database: tab.database,
        name,
        sql: getText(),
      },
      {
        onSuccess: (record) => {
          dispatch({
            type: "bindSaved",
            tabId: tab.id,
            saved: record,
            dirty: isDirty(getText(), record.sql),
          });
          setMode(null);
          toast.success("Saved");
        },
        onSettled: () => {
          inFlight.current = false;
        },
      },
    );
  }

  function submitRename(name: string) {
    if (inFlight.current || !current) return;
    inFlight.current = true;
    rename.mutate(
      { query: current, name },
      {
        onSuccess: () => {
          setMode(null);
        },
        onSettled: () => {
          inFlight.current = false;
        },
      },
    );
  }

  function openDialog(next: DialogMode) {
    save.reset();
    rename.reset();
    setMode(next);
  }

  const actions = {
    save: () => {
      if (tab.savedQueryId === null) openDialog("save");
      else persist(tab.savedQueryId, tab.title);
    },
    saveAs: () => {
      openDialog("saveAs");
    },
    rename: () => {
      if (current) openDialog("rename");
    },
    requestDelete: () => {
      if (current) setDeleting(true);
    },
  };

  const failure = mode === "rename" ? rename.error : save.error;
  const dialogs = (
    <>
      {mode !== null && (
        <NameDialog
          key={mode}
          title={DIALOG_TEXT[mode].title}
          submitLabel={DIALOG_TEXT[mode].submit}
          initialName={mode === "rename" ? (current?.name ?? "") : ""}
          pending={mode === "rename" ? rename.isPending : save.isPending}
          error={failure ? errorMessage(failure) : null}
          onSubmit={(name) => {
            if (mode === "rename") submitRename(name);
            else persist("", name);
          }}
          onCancel={() => {
            setMode(null);
          }}
        />
      )}
      <DeleteSavedDialog
        query={deleting ? current : null}
        onConfirm={(query) => {
          setDeleting(false);
          remove.mutate(query);
        }}
        onCancel={() => {
          setDeleting(false);
        }}
      />
    </>
  );

  return { actions, dialogs };
}
