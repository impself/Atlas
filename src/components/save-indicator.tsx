import { AnimatePresence, motion } from "motion/react";
import { AlertCircle, Check, Loader2 } from "lucide-react";
import type { SaveState } from "@/hooks/use-auto-save";

const INDICATOR_TRANSITION = { duration: 0.14, ease: [0.16, 1, 0.3, 1] } as const;

export function SaveIndicator({
  state,
  error,
}: {
  state: SaveState;
  error?: string | null;
}) {
  return (
    <AnimatePresence mode="wait" initial={false}>
      {state !== "idle" && (
        <motion.span
          key={state}
          initial={{ opacity: 0, y: 2 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -2 }}
          transition={INDICATOR_TRANSITION}
          className={
            state === "error"
              ? "inline-flex items-center gap-1 text-xs text-destructive"
              : state === "saved"
                ? "inline-flex items-center gap-1 text-xs text-emerald-600 dark:text-emerald-400"
                : "inline-flex items-center gap-1 text-xs text-muted-foreground"
          }
          title={state === "error" ? (error ?? "保存失败") : undefined}
        >
          {state === "dirty" && "待保存…"}
          {state === "saving" && (
            <>
              <Loader2 className="size-3 animate-spin" />
              保存中…
            </>
          )}
          {state === "saved" && (
            <>
              <Check className="size-3" />
              已保存
            </>
          )}
          {state === "error" && (
            <>
              <AlertCircle className="size-3" />
              保存失败{error ? `：${error}` : ""}
            </>
          )}
        </motion.span>
      )}
    </AnimatePresence>
  );
}
