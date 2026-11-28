import { open, save } from "@tauri-apps/plugin-dialog";
import type { Dispatch } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { errorMessage } from "@/lib/ipc";

import { Field } from "./Field";
import type { ConnectionFormAction, ConnectionFormState } from "./connectionForm";

const SQLITE_FILTERS = [
  { name: "SQLite database", extensions: ["db", "sqlite", "sqlite3", "db3"] },
  { name: "All files", extensions: ["*"] },
];

interface FileSectionProps {
  form: ConnectionFormState;
  dispatch: Dispatch<ConnectionFormAction>;
}

export function FileSection({ form, dispatch }: FileSectionProps) {
  const choose = async (pick: () => Promise<string | null>) => {
    try {
      const path = await pick();
      if (path !== null) dispatch({ type: "set", field: "filePath", value: path });
    } catch (error) {
      toast.error(errorMessage(error));
    }
  };

  return (
    <Field label="Database file" id="conn-file">
      <div className="flex gap-2">
        <Input
          id="conn-file"
          value={form.filePath}
          onChange={(e) => {
            dispatch({ type: "set", field: "filePath", value: e.target.value });
          }}
        />
        <Button
          type="button"
          variant="outline"
          onClick={() => {
            void choose(() => open({ multiple: false, directory: false, filters: SQLITE_FILTERS }));
          }}
        >
          Open…
        </Button>
        <Button
          type="button"
          variant="outline"
          onClick={() => {
            void choose(() => save({ defaultPath: "new.db", filters: SQLITE_FILTERS }));
          }}
        >
          Create…
        </Button>
      </div>
    </Field>
  );
}
