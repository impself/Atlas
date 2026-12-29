import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { DatabaseBackup, FolderSearch } from "lucide-react";
import {
  commands,
  type InsightLensImportResult,
  type InsightLensPreview,
} from "@/bindings";
import { Button } from "@/components/ui/button";
import { callIpc, toIpcError } from "@/lib/ipc";
import { prepareForDatabaseReplace } from "./api";

export function InsightLensImportCard() {
  const qc = useQueryClient();
  const [sourcePath, setSourcePath] = useState("");
  const [preview, setPreview] = useState<InsightLensPreview | null>(null);
  const [overwriteProfile, setOverwriteProfile] = useState(false);
  const [result, setResult] = useState<InsightLensImportResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handlePickAndPreview = async () => {
    setError(null);
    setResult(null);
    try {
      const selected = await openDialog({
        multiple: false,
        filters: [{ name: "SQLite 数据库", extensions: ["db", "sqlite", "sqlite3"] }],
      });
      if (!selected || typeof selected !== "string") {
        return;
      }
      setBusy(true);
      setSourcePath(selected);
      const data = await callIpc(() => commands.previewInsightlensImport(selected));
      setPreview(data);
    } catch (err) {
      setPreview(null);
      setError(toIpcError(err).message);
    } finally {
      setBusy(false);
    }
  };

  const handleImport = async () => {
    if (!sourcePath || !preview || busy) {
      return;
    }
    setError(null);
    try {
      setBusy(true);
      const ready = await prepareForDatabaseReplace("导入历史库");
      if (!ready) {
        return;
      }
      const res = await callIpc(() =>
        commands.runInsightlensImport(sourcePath, overwriteProfile),
      );
      setResult(res);
      await qc.invalidateQueries();
    } catch (err) {
      setError(toIpcError(err).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="space-y-3 rounded-lg border bg-card p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <DatabaseBackup className="size-4 text-muted-foreground" />
          <h2 className="text-sm font-semibold">导入 InsightLens 历史数据库</h2>
        </div>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={busy}
          onClick={() => void handlePickAndPreview()}
        >
          <FolderSearch className="mr-1.5 size-3.5" />
          选择并预览
        </Button>
      </div>

      {sourcePath && (
        <p className="truncate font-mono text-[11px] text-muted-foreground">{sourcePath}</p>
      )}
      {error && <p className="text-xs text-destructive">{error}</p>}

      {preview && (
        <div className="space-y-3 rounded-md border bg-muted/25 p-3 text-xs">
          <div className="flex flex-wrap items-center gap-3">
            <span className="font-medium">源库版本：{preview.user_version}</span>
            <span className="text-muted-foreground">已只读校验，未修改源库</span>
          </div>
          {preview.warnings.length > 0 && (
            <div className="space-y-1 text-amber-600 dark:text-amber-400">
              {preview.warnings.map((w, i) => (
                <div key={i}>{w}</div>
              ))}
            </div>
          )}
          <div className="grid grid-cols-2 gap-x-4 gap-y-1 sm:grid-cols-3">
            {preview.counts
              .filter((c) => c.read > 0)
              .map((c) => (
                <div key={c.category} className="flex justify-between gap-2">
                  <span className="text-muted-foreground">{c.category}</span>
                  <span className="tabular-nums font-medium">{c.read}</span>
                </div>
              ))}
          </div>
          {preview.has_profile_conflict && (
            <label className="flex cursor-pointer items-center gap-2 pt-1">
              <input
                type="checkbox"
                checked={overwriteProfile}
                onChange={(e) => setOverwriteProfile(e.target.checked)}
                className="accent-primary"
              />
              <span>使用历史库覆盖当前个人画像与背景设置</span>
            </label>
          )}
          <div className="flex justify-end">
            <Button
              type="button"
              size="sm"
              disabled={busy}
              onClick={() => void handleImport()}
            >
              {busy ? "导入中…" : "确认导入到 Atlas"}
            </Button>
          </div>
        </div>
      )}

      {result && (
        <div className="space-y-2 rounded-md border border-emerald-500/30 bg-emerald-500/5 p-3 text-xs">
          <div className="font-medium">
            导入完成 · 备份：{result.backup_file} · 转换图片 {result.converted_images} 张
          </div>
          <div className="grid grid-cols-1 gap-1 sm:grid-cols-2">
            {result.stats
              .filter((s) => s.read > 0)
              .map((s) => (
                <div key={s.category} className="flex justify-between gap-2 tabular-nums">
                  <span className="text-muted-foreground">{s.category}</span>
                  <span>
                    读取 {s.read} / 新增 {s.inserted} / 复用 {s.reused} / 跳过 {s.skipped}
                    {s.failed > 0 ? ` / 失败 ${s.failed}` : ""}
                  </span>
                </div>
              ))}
          </div>
          {result.warnings.length > 0 && (
            <div className="space-y-1 border-t pt-2 text-amber-600 dark:text-amber-400">
              {result.warnings.map((w, i) => (
                <div key={i}>{w}</div>
              ))}
            </div>
          )}
          {result.failures.length > 0 && (
            <div className="space-y-1 border-t pt-2 text-destructive">
              {result.failures.map((f, i) => (
                <div key={i}>{f}</div>
              ))}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
