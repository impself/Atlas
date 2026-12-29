import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  Archive,
  FileJson,
  FolderOpen,
  HardDriveDownload,
  RefreshCw,
  RotateCcw,
  Trash2,
} from "lucide-react";
import { commands, type BackupSnapshotInfo } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { AiSettingsCard } from "@/features/ai/ai-settings-card";
import { InsightLensImportCard } from "./insightlens-import-card";
import { ReadingSettingsCard } from "./reading-settings-card";
import { callIpc, toIpcError } from "@/lib/ipc";
import { formatBytes, formatShortDate } from "@/lib/labels";
import { useUiStore, type ThemeMode } from "@/stores/ui";
import { useDirtyStore } from "@/stores/dirty";
import {
  prepareForDatabaseReplace,
  useBackups,
  useCleanupOrphans,
  useCreateManualBackup,
  useDataDir,
  useOrphanAssets,
  useRebuildSearchIndex,
  useRestoreBackup,
  useStartupWarnings,
} from "./api";

/** 一级导航底部「数据备份与设置」：分级热备、一键 WAL 安全恢复、.zip 整包归档、FTS 重建、孤儿图片清理与主题切换。 */
export function SettingsPage() {
  const queryClient = useQueryClient();
  const theme = useUiStore((s) => s.theme);
  const setTheme = useUiStore((s) => s.setTheme);

  const backups = useBackups();
  const warnings = useStartupWarnings();
  const dataDir = useDataDir();
  const orphans = useOrphanAssets();

  const createManual = useCreateManualBackup();
  const restoreBackup = useRestoreBackup();
  const rebuildIndex = useRebuildSearchIndex();
  const cleanupOrphans = useCleanupOrphans();

  const [restoreTarget, setRestoreTarget] = useState<BackupSnapshotInfo | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const runAction = async (fn: () => Promise<string>) => {
    try {
      setBusy(true);
      setError(null);
      setNotice(await fn());
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    } finally {
      setBusy(false);
    }
  };

  const handleOpenDataDir = () =>
    runAction(async () => {
      if (!dataDir.data) {
        return "数据目录尚未就绪";
      }
      await callIpc(() => commands.openLocalPath(dataDir.data));
      return "已在系统文件管理器中打开数据目录。";
    });

  const handleManualBackup = () =>
    runAction(async () => {
      const name = await createManual.mutateAsync();
      return `已创建保护快照：${name}`;
    });

  const handleConfirmRestore = async () => {
    if (!restoreTarget) {
      return;
    }
    try {
      setBusy(true);
      setError(null);
      const ready = await prepareForDatabaseReplace("恢复快照");
      if (!ready) {
        return;
      }
      const resultWarnings = await restoreBackup.mutateAsync({
        slot: restoreTarget.slot,
        fileName: restoreTarget.file_name,
      });
      setRestoreTarget(null);
      setNotice(
        resultWarnings.length === 0
          ? `已安全恢复至快照：${restoreTarget.file_name}`
          : `已恢复至 ${restoreTarget.file_name}（提示：${resultWarnings.join("；")}）`,
      );
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    } finally {
      setBusy(false);
    }
  };

  const handleExportZip = () =>
    runAction(async () => {
      const dest = await saveDialog({
        defaultPath: `atlas-backup-${new Date().toISOString().slice(0, 10)}.zip`,
        filters: [{ name: "Atlas Zip Archive", extensions: ["zip"] }],
      });
      if (!dest) {
        return "已取消导出。";
      }
      const out = await callIpc(() => commands.exportFullZip(dest));
      return `已导出全量归档：${out}`;
    });

  const handleImportZip = () =>
    runAction(async () => {
      const picked = await openDialog({
        multiple: false,
        filters: [{ name: "Atlas Zip Archive", extensions: ["zip"] }],
      });
      if (typeof picked !== "string") {
        return "已取消导入。";
      }
      const ready = await prepareForDatabaseReplace("导入归档");
      if (!ready) {
        return "已取消导入。";
      }
      const res = await callIpc(() => commands.importFullZip(picked));
      useDirtyStore.getState().discardAll();
      await queryClient.resetQueries();
      return res.warnings.length === 0
        ? `已安全导入归档，恢复图片 ${res.restored_assets} 张。`
        : `已安全导入归档，恢复图片 ${res.restored_assets} 张（提示：${res.warnings.join("；")}）。`;
    });

  const handleExportJson = () =>
    runAction(async () => {
      const dest = await saveDialog({
        defaultPath: `atlas-dump-${new Date().toISOString().slice(0, 10)}.json`,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!dest) {
        return "已取消导出。";
      }
      const out = await callIpc(() => commands.exportFullJson(dest));
      return `已导出全量 JSON：${out}`;
    });

  const handleRebuildIndex = () =>
    runAction(async () => {
      const res = await rebuildIndex.mutateAsync();
      return `已重建全文索引，共索引 ${res.indexed_count} 条实体。`;
    });

  const handleCleanupOrphans = () =>
    runAction(async () => {
      const res = await cleanupOrphans.mutateAsync();
      return `已清理 ${res.deleted_count} 张孤儿图片，释放 ${formatBytes(res.reclaimed_bytes ?? 0)}。`;
    });

  const orphanTotalBytes = (orphans.data ?? []).reduce((sum, item) => sum + (item.size_bytes ?? 0), 0);

  return (
    <div className="flex flex-1 flex-col gap-5 overflow-y-auto p-6">
      <header>
        <h1 className="text-xl font-semibold tracking-tight">数据备份与设置</h1>
        <p className="mt-1 text-xs text-muted-foreground">
          本地 SQLite 数据库 + 内容寻址图片目录（$APPDATA/assets/）为唯一真源。
        </p>
      </header>

      {(warnings.data?.length ?? 0) > 0 && (
        <div role="alert" className="flex items-start gap-2 rounded-lg border border-amber-500/40 bg-amber-500/10 p-3 text-xs">
          <AlertTriangle className="mt-0.5 size-4 shrink-0 text-amber-600 dark:text-amber-400" />
          <div className="flex flex-col gap-1">
            {warnings.data?.map((w, idx) => (
              <span key={idx}>{w}</span>
            ))}
          </div>
        </div>
      )}

      {notice !== null && (
        <p className="rounded-md border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-700 dark:text-emerald-300">
          {notice}
        </p>
      )}
      {error !== null && (
        <p role="alert" className="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs text-destructive">
          {error}
        </p>
      )}

      {/* 外观 */}
      <section className="flex flex-col gap-3 rounded-lg border bg-card p-4">
        <h2 className="text-sm font-semibold">外观主题</h2>
        <div className="inline-flex w-fit rounded-lg bg-muted p-1">
          {(
            [
              ["light", "浅色"],
              ["dark", "深色"],
              ["system", "跟随系统"],
            ] as Array<[ThemeMode, string]>
          ).map(([mode, label]) => (
            <button
              key={mode}
              type="button"
              onClick={() => setTheme(mode)}
              className={`rounded-md px-3 py-1 text-xs font-medium transition-colors ${
                theme === mode ? "bg-background shadow-xs" : "text-muted-foreground hover:text-foreground"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      </section>

      {/* AI 助手 */}
      <AiSettingsCard />

      {/* 数据目录与归档 */}
      <section className="flex flex-col gap-3 rounded-lg border bg-card p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-semibold">数据目录与整包迁移</h2>
            <p className="mt-0.5 font-mono text-xs text-muted-foreground">{dataDir.data ?? "读取中…"}</p>
          </div>
          <Button variant="outline" size="sm" onClick={() => void handleOpenDataDir()} disabled={busy}>
            <FolderOpen className="size-3.5" />
            打开目录
          </Button>
        </div>

        <div className="flex flex-wrap gap-2">
          <Button size="sm" onClick={() => void handleManualBackup()} disabled={busy}>
            <HardDriveDownload className="size-3.5" />
            立即创建保护快照
          </Button>
          <Button variant="outline" size="sm" onClick={() => void handleExportZip()} disabled={busy}>
            <Archive className="size-3.5" />
            导出 .zip 全量归档
          </Button>
          <Button variant="outline" size="sm" onClick={() => void handleImportZip()} disabled={busy}>
            <RotateCcw className="size-3.5" />
            从 .zip 归档恢复
          </Button>
          <Button variant="outline" size="sm" onClick={() => void handleExportJson()} disabled={busy}>
            <FileJson className="size-3.5" />
            导出全量 JSON
          </Button>
        </div>
      </section>

      {/* 维护工具 */}
      <section className="flex flex-wrap items-center justify-between gap-3 rounded-lg border bg-card p-4">
        <div className="flex flex-col gap-0.5">
          <h2 className="text-sm font-semibold">索引与资源维护</h2>
          <p className="text-xs text-muted-foreground">
            当前检测到 {orphans.data?.length ?? 0} 张未引用孤儿图片（{formatBytes(orphanTotalBytes)}）。
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button variant="outline" size="sm" onClick={() => void handleRebuildIndex()} disabled={busy}>
            <RefreshCw className="size-3.5" />
            重建 FTS 搜索索引
          </Button>
          <Button
            variant="outline"
            size="sm"
            onClick={() => void handleCleanupOrphans()}
            disabled={busy || (orphans.data?.length ?? 0) === 0}
          >
            <Trash2 className="size-3.5" />
            清理孤儿图片
          </Button>
        </div>
      </section>

      {/* 分级快照列表 */}
      <section className="flex flex-col gap-3 rounded-lg border bg-card p-4">
        <div>
          <h2 className="text-sm font-semibold">分级热备快照</h2>
          <p className="text-xs text-muted-foreground">
            每日快照保留最近 14 份，迁移前快照保留最近 5 份，手动快照单独保存。恢复流程会自动排空连接池、清理 `-wal/-shm` 并原子替换主库。
          </p>
        </div>

        {(backups.data?.length ?? 0) === 0 ? (
          <p className="text-xs text-muted-foreground">暂无快照记录。</p>
        ) : (
          <ul className="divide-y rounded-md border">
            {backups.data?.map((snap) => (
              <li key={`${snap.slot}:${snap.file_name}`} className="flex items-center justify-between gap-3 px-3 py-2.5 text-xs">
                <div className="flex min-w-0 items-center gap-2">
                  <Badge variant={snap.slot === "pre-migration" ? "default" : "secondary"}>
                    {snap.slot === "manual" ? "手动" : snap.slot}
                  </Badge>
                  <span className="truncate font-mono">{snap.file_name}</span>
                </div>
                <div className="flex shrink-0 items-center gap-3 text-muted-foreground">
                  <span>{formatBytes(snap.size_bytes ?? 0)}</span>
                  <span>{formatShortDate(snap.modified_at)}</span>
                  <Button
                    variant="outline"
                    size="xs"
                    onClick={() => setRestoreTarget(snap)}
                  >
                    安全恢复
                  </Button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </section>

      <ReadingSettingsCard />

      <InsightLensImportCard />

      <ConfirmDialog
        open={restoreTarget !== null}
        onOpenChange={(open) => {
          if (!open) {
            setRestoreTarget(null);
          }
        }}
        title="从快照执行 WAL 安全恢复"
        description={`将排空连接池、清理残留日志并以「${restoreTarget?.file_name ?? ""}」原子替换当前数据库。当前未备份的新增数据会被覆盖。`}
        confirmLabel="确认恢复"
        destructive
        pending={restoreBackup.isPending}
        onConfirm={handleConfirmRestore}
      />
    </div>
  );
}
