import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type CreateHarvestInput,
  type Harvest,
  type HarvestKind,
  type UpdateHarvestInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useHarvests(projectId: string, kind?: HarvestKind) {
  return useQuery({
    queryKey: queryKeys.harvests.project(projectId, kind),
    queryFn: () => callIpc(() => commands.listHarvests(projectId, kind ?? null)),
    enabled: projectId !== "",
  });
}

export function useCreateHarvest() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateHarvestInput) => callIpc(() => commands.createHarvest(input)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.harvests.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
    },
  });
}

export function useUpdateHarvest() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateHarvestInput }) =>
      callIpc(() => commands.updateHarvest(id, input)),
    onSuccess: (updated) => {
      queryClient.setQueriesData<Harvest[]>(
        { queryKey: queryKeys.harvests.all },
        (prev) =>
          Array.isArray(prev)
            ? prev.map((item) => (item.id === updated.id ? updated : item))
            : prev,
      );
      void queryClient.invalidateQueries({ queryKey: queryKeys.harvests.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
    },
  });
}

export function useDeleteHarvest() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteHarvest(id)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.harvests.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
    },
  });
}
