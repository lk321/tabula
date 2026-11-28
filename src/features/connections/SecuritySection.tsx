import type { Dispatch } from "react";

import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

import {
  isSslMode,
  SSL_OPTIONS,
  type ConnectionFormAction,
  type ConnectionFormState,
} from "./connectionForm";

interface SecuritySectionProps {
  form: ConnectionFormState;
  dispatch: Dispatch<ConnectionFormAction>;
}

export function SecuritySection({ form, dispatch }: SecuritySectionProps) {
  return (
    <>
      {form.engine !== "sqlite" && (
        <>
          <div className="grid gap-1">
            <Label htmlFor="conn-ssl" className="text-xs">
              SSL mode
            </Label>
            <Select
              value={form.sslMode}
              onValueChange={(value) => {
                if (isSslMode(value)) dispatch({ type: "setSslMode", sslMode: value });
              }}
            >
              <SelectTrigger id="conn-ssl" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {SSL_OPTIONS.map((option) => (
                  <SelectItem key={option.value} value={option.value}>
                    {option.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <div className="flex items-center gap-2">
            <Checkbox
              id="conn-trust"
              checked={form.trustServerCertificate}
              onCheckedChange={(checked) => {
                dispatch({ type: "setTrustCertificate", value: checked === true });
              }}
            />
            <Label htmlFor="conn-trust" className="text-xs">
              Trust server certificate
            </Label>
          </div>
        </>
      )}
      <div className="grid gap-1">
        <div className="flex items-center gap-2">
          <Checkbox
            id="conn-production"
            checked={form.production}
            onCheckedChange={(checked) => {
              dispatch({ type: "setProduction", value: checked === true });
            }}
          />
          <Label htmlFor="conn-production" className="text-xs">
            Production connection
          </Label>
        </div>
        <p className="text-muted-foreground pl-6 text-xs">
          Every write statement will ask for confirmation.
        </p>
      </div>
    </>
  );
}
