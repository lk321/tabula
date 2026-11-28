import { useQuery } from "@tanstack/react-query";
import { Loader2 } from "lucide-react";

import { errorMessage, ipc } from "@/lib/ipc";
import type { ObjectRef } from "@/types/ipc";

import { DocumentEditor } from "./DocumentEditor";

interface DocumentLoaderProps {
  connectionId: string;
  object: ObjectRef;
  idJson: string;
  pendingText: string | null;
  pendingOriginal: string | null;
  onSave: (text: string, original: string) => void;
  onCancel: () => void;
}

export function DocumentLoader({
  connectionId,
  object,
  idJson,
  pendingText,
  pendingOriginal,
  onSave,
  onCancel,
}: DocumentLoaderProps) {
  const loaded = useQuery({
    queryKey: ["documentText", connectionId, object, idJson],
    queryFn: () => ipc.getDocumentText(connectionId, object, idJson),
    enabled: pendingText === null,
    gcTime: 0,
    staleTime: 0,
    retry: false,
  });
  const original = pendingOriginal ?? loaded.data;
  const initialText = pendingText ?? loaded.data;
  if (initialText === undefined || original === undefined) {
    return (
      <div className="text-muted-foreground flex items-center gap-2 p-2">
        {loaded.error ? (
          <span className="text-destructive">{errorMessage(loaded.error)}</span>
        ) : (
          <>
            <Loader2 className="size-3.5 animate-spin" />
            Loading document...
          </>
        )}
      </div>
    );
  }
  return (
    <DocumentEditor
      initialText={initialText}
      saveLabel="Done"
      cancelLabel="Cancel"
      onSave={(text) => {
        onSave(text, original);
      }}
      onCancel={onCancel}
    />
  );
}
