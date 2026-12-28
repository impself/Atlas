import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type CreatePromptCategoryInput,
  type CreatePromptInput,
  type PromptFilter,
  type UpdatePromptCategoryInput,
  type UpdatePromptInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function usePromptCategories() {
  return useQuery({
    queryKey: queryKeys.prompts.categories(),
    queryFn: () => callIpc(() => commands.listPromptCategories()),
  });
}

export function useCreatePromptCategory() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreatePromptCategoryInput) =>
      callIpc(() => commands.createPromptCategory(input)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.prompts.categories() });
    },
  });
}

export function useUpdatePromptCategory() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdatePromptCategoryInput }) =>
      callIpc(() => commands.updatePromptCategory(id, input)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.prompts.all });
    },
  });
}

export function useDeletePromptCategory() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deletePromptCategory(id)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.prompts.all });
    },
  });
}

export function usePrompts(filter: PromptFilter) {
  return useQuery({
    queryKey: queryKeys.prompts.list(filter),
    queryFn: () => callIpc(() => commands.listPrompts(filter)),
  });
}

export function usePromptDetail(id: string) {
  return useQuery({
    queryKey: queryKeys.prompts.detail(id),
    queryFn: () => callIpc(() => commands.getPrompt(id)),
    enabled: id !== "",
  });
}

export function usePromptTagStats() {
  return useQuery({
    queryKey: queryKeys.prompts.tags(),
    queryFn: () => callIpc(() => commands.listPromptTagStats()),
  });
}

export function useCreatePrompt() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreatePromptInput) => callIpc(() => commands.createPrompt(input)),
    onSuccess: (created) => {
      qc.setQueryData(queryKeys.prompts.detail(created.id), created);
      void qc.invalidateQueries({ queryKey: queryKeys.prompts.all });
    },
  });
}

export function useUpdatePrompt() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdatePromptInput }) =>
      callIpc(() => commands.updatePrompt(id, input)),
    onSuccess: (updated) => {
      qc.setQueryData(queryKeys.prompts.detail(updated.id), updated);
      void qc.invalidateQueries({ queryKey: ["prompts", "list"] });
      void qc.invalidateQueries({ queryKey: queryKeys.prompts.tags() });
    },
  });
}

export function useRecordPromptUsed() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.recordPromptUsed(id)),
    onSuccess: (updated) => {
      qc.setQueryData(queryKeys.prompts.detail(updated.id), updated);
      void qc.invalidateQueries({ queryKey: ["prompts", "list"] });
    },
  });
}

export function useDuplicatePrompt() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.duplicatePrompt(id)),
    onSuccess: (created) => {
      qc.setQueryData(queryKeys.prompts.detail(created.id), created);
      void qc.invalidateQueries({ queryKey: queryKeys.prompts.all });
    },
  });
}

export function useDeletePrompt() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deletePrompt(id)),
    onSuccess: (_, id) => {
      qc.removeQueries({ queryKey: queryKeys.prompts.detail(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.prompts.all });
    },
  });
}

export function useImportPromptVaultDb() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (dbPath: string) => callIpc(() => commands.importPromptVaultDb(dbPath)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.prompts.all });
    },
  });
}
