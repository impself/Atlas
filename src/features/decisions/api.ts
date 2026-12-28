import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type CreateDecisionInput,
  type Decision,
  type UpdateDecisionInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useDecisions(projectId: string) {
  return useQuery({
    queryKey: queryKeys.decisions.project(projectId),
    queryFn: () => callIpc(() => commands.listDecisions(projectId)),
    enabled: projectId !== "",
  });
}

export function useCreateDecision() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateDecisionInput) => callIpc(() => commands.createDecision(input)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.decisions.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
    },
  });
}

export function useUpdateDecision() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateDecisionInput }) =>
      callIpc(() => commands.updateDecision(id, input)),
    onSuccess: (updated) => {
      queryClient.setQueryData<Decision[]>(
        queryKeys.decisions.project(updated.project_id),
        (prev) => (prev ? prev.map((item) => (item.id === updated.id ? updated : item)) : prev),
      );
      void queryClient.invalidateQueries({ queryKey: queryKeys.decisions.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
    },
  });
}

export function useDeleteDecision() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteDecision(id)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.decisions.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
    },
  });
}

export function useExtractStarFromDecision() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (decisionId: string) => callIpc(() => commands.extractStarFromDecision(decisionId)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.harvests.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
    },
  });
}
