import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands } from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";
import { flushAllDirty } from "@/stores/dirty";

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
    onSuccess: () => queryClient.invalidateQueries(),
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
