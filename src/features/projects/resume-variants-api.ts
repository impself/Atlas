import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type GenerateResumeVariantsInput,
  type ProjectResumeVariant,
  type SaveResumeVariantInput,
  type UpdateResumeVariantInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useProjectResumeVariants(projectId: string) {
  return useQuery({
    queryKey: queryKeys.projects.resumeVariants(projectId),
    queryFn: () => callIpc(() => commands.listProjectResumeVariants(projectId)),
    enabled: projectId !== "",
  });
}

export function useSaveResumeVariant(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: SaveResumeVariantInput) =>
      callIpc(() => commands.saveProjectResumeVariant(input)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.projects.resumeVariants(projectId) });
      void qc.invalidateQueries({ queryKey: queryKeys.projects.detail(projectId) });
    },
  });
}

export function useUpdateResumeVariant(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateResumeVariantInput }) =>
      callIpc(() => commands.updateProjectResumeVariant(id, input)),
    onSuccess: (updated) => {
      qc.setQueryData<ProjectResumeVariant[]>(
        queryKeys.projects.resumeVariants(projectId),
        (prev) => (prev ? prev.map((v) => (v.id === updated.id ? updated : v)) : prev),
      );
      if (updated.is_active) {
        void qc.invalidateQueries({ queryKey: queryKeys.projects.detail(projectId) });
      }
    },
  });
}

export function useSetActiveResumeVariant(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.setActiveProjectResumeVariant(id)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.projects.resumeVariants(projectId) });
      void qc.invalidateQueries({ queryKey: queryKeys.projects.detail(projectId) });
    },
  });
}

export function useDeleteResumeVariant(projectId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteProjectResumeVariant(id)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.projects.resumeVariants(projectId) });
      void qc.invalidateQueries({ queryKey: queryKeys.projects.detail(projectId) });
    },
  });
}

export function useAiGenerateResumeVariants() {
  return useMutation({
    mutationFn: (input: GenerateResumeVariantsInput) =>
      callIpc(() => commands.aiGenerateProjectResumeVariants(input)),
  });
}
