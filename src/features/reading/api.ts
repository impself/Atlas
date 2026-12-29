import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type ArticleDetail,
  type ArticleFilter,
  type ReadingStatus,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useLibraryStats() {
  return useQuery({
    queryKey: queryKeys.reading.stats(),
    queryFn: () => callIpc(() => commands.getLibraryStats()),
  });
}

export function useArticles(filter: ArticleFilter) {
  return useQuery({
    queryKey: queryKeys.reading.list(filter),
    queryFn: () => callIpc(() => commands.listArticles(filter)),
  });
}

export function useArticleDetail(id: string) {
  return useQuery({
    queryKey: queryKeys.reading.detail(id),
    queryFn: () => callIpc(() => commands.getArticle(id)),
    enabled: id !== "",
  });
}

export function useArticleDeleteImpact(id: string, enabled: boolean) {
  return useQuery({
    queryKey: queryKeys.reading.deleteImpact(id),
    queryFn: () => callIpc(() => commands.getArticleDeleteImpact(id)),
    enabled: enabled && id !== "",
  });
}

export function useSaveArticleFromUrl() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (url: string) => callIpc(() => commands.saveArticleFromUrl(url)),
    onSuccess: (result) => {
      qc.setQueryData(queryKeys.reading.detail(result.article.article.id), result.article);
      void qc.invalidateQueries({ queryKey: queryKeys.reading.stats() });
      void qc.invalidateQueries({ queryKey: ["reading", "list"] });
    },
  });
}

export function useSetArticleFavorite() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ articleId, favorite }: { articleId: string; favorite: boolean }) =>
      callIpc(() => commands.setArticleFavorite(articleId, favorite)),
    onSuccess: (state) => {
      qc.setQueryData<ArticleDetail>(queryKeys.reading.detail(state.article_id), (prev) =>
        prev ? { ...prev, reading_state: state } : prev,
      );
      void qc.invalidateQueries({ queryKey: queryKeys.reading.stats() });
      void qc.invalidateQueries({ queryKey: ["reading", "list"] });
    },
  });
}

export function useSetArticleReadingStatus() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ articleId, status }: { articleId: string; status: ReadingStatus }) =>
      callIpc(() => commands.setArticleReadingStatus(articleId, status)),
    onSuccess: (state) => {
      qc.setQueryData<ArticleDetail>(queryKeys.reading.detail(state.article_id), (prev) =>
        prev ? { ...prev, reading_state: state } : prev,
      );
      void qc.invalidateQueries({ queryKey: queryKeys.reading.stats() });
      void qc.invalidateQueries({ queryKey: ["reading", "list"] });
    },
  });
}

export function useDeleteArticle() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (articleId: string) => callIpc(() => commands.deleteArticle(articleId)),
    onSuccess: (_, articleId) => {
      qc.removeQueries({ queryKey: queryKeys.reading.detail(articleId) });
      void qc.invalidateQueries({ queryKey: queryKeys.reading.all });
    },
  });
}
