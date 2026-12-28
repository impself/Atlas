import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type CreatePitfallInput,
  type PitfallFilter,
  type UpdatePitfallInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function usePitfallDetail(id: string) {
  return useQuery({
    queryKey: queryKeys.pitfalls.detail(id),
    queryFn: () => callIpc(() => commands.getPitfall(id)),
    enabled: id !== "",
  });
}

export function usePitfalls(filter: PitfallFilter) {
  return useQuery({
    queryKey: queryKeys.pitfalls.list(filter),
    queryFn: () => callIpc(() => commands.listPitfalls(filter)),
  });
}

export function useCreatePitfall() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreatePitfallInput) => callIpc(() => commands.createPitfall(input)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.pitfalls.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.skills.all });
    },
  });
}

export function useUpdatePitfall() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdatePitfallInput }) =>
      callIpc(() => commands.updatePitfall(id, input)),
    onSuccess: (updated) => {
      queryClient.setQueryData(queryKeys.pitfalls.detail(updated.id), updated);
      void queryClient.invalidateQueries({ queryKey: queryKeys.pitfalls.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.skills.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.harvests.all });
    },
  });
}

export function useDeletePitfall() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deletePitfall(id)),
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: queryKeys.pitfalls.detail(id) });
      void queryClient.invalidateQueries({ queryKey: queryKeys.pitfalls.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.skills.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.harvests.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.links.all });
    },
  });
}

export function useExtractStarFromPitfall() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      pitfallId,
      targetProjectId,
    }: {
      pitfallId: string;
      targetProjectId: string | null;
    }) => callIpc(() => commands.extractStarFromPitfall(pitfallId, targetProjectId)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.harvests.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
    },
  });
}
