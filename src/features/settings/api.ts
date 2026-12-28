import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { confirm } from "@tauri-apps/plugin-dialog";
import { commands } from "@/bindings";
import { callIpc, toIpcError } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";
import { flushAllDirty, useDirtyStore } from "@/stores/dirty";

/**
 * 替换当前数据库（恢复快照 / 导入归档）前统一处理未落盘草稿：
 * 先尝试保存全部挂起编辑；若有失败条目，则经用户确认后显式丢弃，杜绝旧草稿写回恢复后的库。
 */
export async function prepareForDatabaseReplace(actionLabel: string): Promise<boolean> {
  const hasDirty = Object.keys(useDirtyStore.getState().pending).length > 0;
  if (!hasDirty) {
    return true;
  }
  const failures = await flushAllDirty();
  if (failures.length === 0) {
    return true;
  }
  const details = failures
    .map(({ id, error }) => `- ${id}: ${toIpcError(error).message}`)
    .join("\n");
  const discardAndProceed = await confirm(
    `有 ${failures.length} 处未保存修改无法写入当前数据库：\n${details}\n\n继续${actionLabel}将放弃这些未保存修改，是否继续？`,
    {
      title: "存在未保存修改",
      kind: "warning",
      okLabel: `放弃并${actionLabel}`,
      cancelLabel: "取消",
    },
  );
  if (!discardAndProceed) {
    return false;
  }
  useDirtyStore.getState().discardAll();
  return true;
}

export function useBackups() {
  return useQuery({
    queryKey: queryKeys.backups.all,
    queryFn: () => callIpc(() => commands.listBackups()),
  });
}

export function useStartupWarnings() {
  return useQuery({
    queryKey: queryKeys.backups.warnings,
    queryFn: () => callIpc(() => commands.getStartupWarnings()),
  });
}

export function useDataDir() {
  return useQuery({
    queryKey: queryKeys.backups.dataDir,
    queryFn: () => callIpc(() => commands.getDataDir()),
  });
}

export function useOrphanAssets() {
  return useQuery({
    queryKey: queryKeys.assets.orphans,
    queryFn: () => callIpc(() => commands.scanOrphanAssets()),
  });
}

export function useCreateManualBackup() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async () => {
      const [failure] = await flushAllDirty();
      if (failure) {
        throw failure.error;
      }
      return callIpc(() => commands.createManualBackup());
    },
    onSuccess: () => queryClient.invalidateQueries({ queryKey: queryKeys.backups.all }),
  });
}

export function useRestoreBackup() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ slot, fileName }: { slot: string; fileName: string }) =>
      callIpc(() => commands.restoreBackupSnapshot(slot, fileName)),
    onSuccess: async () => {
      useDirtyStore.getState().discardAll();
      await queryClient.resetQueries();
    },
  });
}

export function useRebuildSearchIndex() {
  return useMutation({
    mutationFn: () => callIpc(() => commands.rebuildSearchIndex()),
  });
}

export function useCleanupOrphans() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => callIpc(() => commands.cleanupOrphanAssets()),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: queryKeys.assets.orphans }),
  });
}
