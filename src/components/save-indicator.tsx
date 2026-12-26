import { AlertCircle, Check, Loader2 } from "lucide-react";
import type { SaveState } from "@/hooks/use-auto-save";

export function SaveIndicator({
  state,
  error,
}: {
  state: SaveState;
  error?: string | null;
}) {
  if (state === "idle") {
    return null;
  }
  if (state === "dirty") {
    return <span className="text-xs text-muted-foreground">待保存…</span>;
  }
  if (state === "saving") {
    return (
      <span className="inline-flex items-center gap-1 text-xs text-muted-foreground">
        <Loader2 className="size-3 animate-spin" />
        保存中…
      </span>
    );
  }
  if (state === "saved") {
    return (
      <span className="inline-flex items-center gap-1 text-xs text-muted-foreground">
        <Check className="size-3" />
        已保存
      </span>
    );
  }
  return (
    <span
      className="inline-flex items-center gap-1 text-xs text-destructive"
      title={error ?? "保存失败"}
    >
      <AlertCircle className="size-3" />
      保存失败{error ? `：${error}` : ""}
    </span>
  );
}
