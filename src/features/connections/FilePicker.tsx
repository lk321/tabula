import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { errorMessage } from "@/lib/ipc";

import { Field } from "./Field";

interface FilePickerProps {
  id: string;
  label: string;
  value: string;
  onChange: (path: string) => void;
}

export function FilePicker({ id, label, value, onChange }: FilePickerProps) {
  const browse = async () => {
    try {
      const path = await open({ multiple: false, directory: false });
      if (path !== null) onChange(path);
    } catch (error) {
      toast.error(errorMessage(error));
    }
  };

  return (
    <Field label={label} id={id}>
      <div className="flex gap-2">
        <Input
          id={id}
          value={value}
          onChange={(event) => {
            onChange(event.target.value);
          }}
        />
        <Button
          type="button"
          variant="outline"
          onClick={() => {
            void browse();
          }}
        >
          Browse…
        </Button>
        {value !== "" && (
          <Button
            type="button"
            variant="ghost"
            aria-label={`Clear ${label}`}
            onClick={() => {
              onChange("");
            }}
          >
            Clear
          </Button>
        )}
      </div>
    </Field>
  );
}
