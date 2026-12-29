import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type AskArticleChatInput,
  type SaveChatMemoryInput,
} from "@/bindings";
import { useReadingTaskStore } from "@/features/reading/ai-api";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useArticleChatTurns(articleId: string) {
  return useQuery({
    queryKey: queryKeys.reading.chatTurns(articleId),
    queryFn: () => callIpc(() => commands.listArticleChatTurns(articleId)),
    enabled: articleId !== "",
  });
}

export function useArticleChatMemories(articleId: string) {
  return useQuery({
    queryKey: queryKeys.reading.chatMemories(articleId),
    queryFn: () => callIpc(() => commands.listArticleChatMemories(articleId)),
    enabled: articleId !== "",
  });
}

export function useStartArticleChat() {
  return useMutation({
    mutationFn: (input: AskArticleChatInput) =>
      callIpc(() => commands.startArticleChat(input)),
    onSuccess: (task) => {
      useReadingTaskStore.getState().upsertTask(task);
    },
  });
}

export function useClearArticleChat(articleId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => callIpc(() => commands.clearArticleChat(articleId)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.reading.chatTurns(articleId) });
      void qc.invalidateQueries({ queryKey: queryKeys.reading.chatMemories(articleId) });
    },
  });
}

export function useSaveChatMemory(articleId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: SaveChatMemoryInput) =>
      callIpc(() => commands.saveArticleChatMemory(input)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.reading.chatMemories(articleId) });
    },
  });
}

export function useDeleteChatMemory(articleId: string) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteArticleChatMemory(id)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.reading.chatMemories(articleId) });
    },
  });
}
