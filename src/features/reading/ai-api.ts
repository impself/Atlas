import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { create } from "zustand";
import {
  commands,
  type AnalysisMode,
  type ReadingFeedbackRating,
  type SaveReadingPreferencesInput,
  type TaskSnapshot,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

interface TaskStreamPayload {
  task_id: string;
  article_id?: string | null;
  chunk: string;
  clear: boolean;
}

interface ReadingTaskUiState {
  tasks: TaskSnapshot[];
  streams: Record<string, string>;
  open: boolean;
  setOpen: (open: boolean) => void;
  setTasks: (tasks: TaskSnapshot[]) => void;
  upsertTask: (task: TaskSnapshot) => void;
  appendStream: (taskId: string, chunk: string) => void;
  clearStream: (taskId: string) => void;
}

export const useReadingTaskStore = create<ReadingTaskUiState>((set) => ({
  tasks: [],
  streams: {},
  open: false,
  setOpen: (open) => set({ open }),
  setTasks: (tasks) => set({ tasks }),
  upsertTask: (task) =>
    set((state) => {
      const idx = state.tasks.findIndex((t) => t.id === task.id);
      const next =
        idx === -1
          ? [task, ...state.tasks]
          : state.tasks.map((t, i) => (i === idx ? task : t));
      return { tasks: next.slice(0, 80) };
    }),
  appendStream: (taskId, chunk) =>
    set((state) => {
      const prev = state.streams[taskId] ?? "";
      const combined = prev + chunk;
      // 前端仅保留最近 16 KiB 临时思考文本，结束时立即清空
      const trimmed = combined.length > 16384 ? combined.slice(-16384) : combined;
      return { streams: { ...state.streams, [taskId]: trimmed } };
    }),
  clearStream: (taskId) =>
    set((state) => {
      if (!(taskId in state.streams)) {
        return state;
      }
      const next = { ...state.streams };
      delete next[taskId];
      return { streams: next };
    }),
}));

export function useReadingTaskEvents() {
  const qc = useQueryClient();

  useEffect(() => {
    let active = true;
    void callIpc(() => commands.listReadingTasks())
      .then((list) => {
        if (active) {
          useReadingTaskStore.getState().setTasks(list);
        }
      })
      .catch(() => {
        // 初始化拉取失败不影响主壳层挂载
      });

    const unlistenTask = listen<TaskSnapshot>("reading-task-updated", (event) => {
      const task = event.payload;
      const store = useReadingTaskStore.getState();
      store.upsertTask(task);
      if (
        task.state === "completed" ||
        task.state === "failed" ||
        task.state === "cancelled"
      ) {
        store.clearStream(task.id);
      }
      if (task.state === "completed") {
        void qc.invalidateQueries({ queryKey: queryKeys.reading.stats() });
        void qc.invalidateQueries({ queryKey: ["reading", "list"] });
        void qc.invalidateQueries({ queryKey: queryKeys.reading.tagGraph() });
        if (task.kind === "research" || task.kind === "compare") {
          void qc.invalidateQueries({ queryKey: queryKeys.reading.researchReports() });
        }
        if ((task.kind === "topic_qa" || task.kind === "novelty") && task.topic_id) {
          void qc.invalidateQueries({ queryKey: queryKeys.reading.topicReports(task.topic_id) });
          void qc.invalidateQueries({ queryKey: ["reading", "topics"] });
        }
        if (task.kind === "profile") {
          void qc.invalidateQueries({ queryKey: queryKeys.reading.readerInsights() });
          void qc.invalidateQueries({ queryKey: queryKeys.reading.profileStats() });
        }
        if (task.article_id) {
          void qc.invalidateQueries({
            queryKey: queryKeys.reading.analyses(task.article_id),
          });
          void qc.invalidateQueries({
            queryKey: queryKeys.reading.classification(task.article_id),
          });
          void qc.invalidateQueries({
            queryKey: queryKeys.reading.detail(task.article_id),
          });
          if (task.kind === "chat") {
            void qc.invalidateQueries({
              queryKey: queryKeys.reading.chatTurns(task.article_id),
            });
          }
        }
      }
    });

    const unlistenStream = listen<TaskStreamPayload>("reading-task-stream", (event) => {
      const payload = event.payload;
      const store = useReadingTaskStore.getState();
      if (payload.clear) {
        store.clearStream(payload.task_id);
      } else if (payload.chunk) {
        store.appendStream(payload.task_id, payload.chunk);
      }
    });

    return () => {
      active = false;
      void unlistenTask.then((fn) => fn());
      void unlistenStream.then((fn) => fn());
    };
  }, [qc]);
}

export function useReadingCategories() {
  return useQuery({
    queryKey: queryKeys.reading.categories(),
    queryFn: () => callIpc(() => commands.listReadingCategories()),
    staleTime: Infinity,
  });
}

export function useReadingPreferences() {
  return useQuery({
    queryKey: queryKeys.reading.preferences(),
    queryFn: () => callIpc(() => commands.getReadingPreferences()),
  });
}

export function useSaveReadingPreferences() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: SaveReadingPreferencesInput) =>
      callIpc(() => commands.saveReadingPreferences(input)),
    onSuccess: (saved) => {
      qc.setQueryData(queryKeys.reading.preferences(), saved);
    },
  });
}

export function useReadingFeedback(articleId: string) {
  return useQuery({
    queryKey: queryKeys.reading.feedback(articleId),
    queryFn: () => callIpc(() => commands.getReadingFeedback(articleId)),
    enabled: articleId !== "",
  });
}

export function useSetReadingFeedback() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      articleId,
      rating,
      note,
    }: {
      articleId: string;
      rating: ReadingFeedbackRating;
      note: string;
    }) => callIpc(() => commands.setReadingFeedback(articleId, rating, note)),
    onSuccess: (saved) => {
      qc.setQueryData(queryKeys.reading.feedback(saved.article_id), saved);
    },
  });
}

export function useClearReadingFeedback() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (articleId: string) =>
      callIpc(() => commands.clearReadingFeedback(articleId)),
    onSuccess: (_, articleId) => {
      qc.setQueryData(queryKeys.reading.feedback(articleId), null);
    },
  });
}

export function useArticleAnalyses(articleId: string) {
  return useQuery({
    queryKey: queryKeys.reading.analyses(articleId),
    queryFn: () => callIpc(() => commands.listArticleAnalyses(articleId)),
    enabled: articleId !== "",
  });
}

export function useStartArticleAnalysis() {
  return useMutation({
    mutationFn: ({
      articleId,
      mode,
      includeImages,
    }: {
      articleId: string;
      mode: AnalysisMode;
      includeImages: boolean;
    }) => callIpc(() => commands.startArticleAnalysis(articleId, mode, includeImages)),
    onSuccess: (task) => {
      useReadingTaskStore.getState().upsertTask(task);
    },
  });
}

export function useArticleClassification(articleId: string) {
  return useQuery({
    queryKey: queryKeys.reading.classification(articleId),
    queryFn: () => callIpc(() => commands.getArticleClassification(articleId)),
    enabled: articleId !== "",
  });
}

export function useStartArticleClassification() {
  return useMutation({
    mutationFn: (articleId: string) =>
      callIpc(() => commands.startArticleClassification(articleId)),
    onSuccess: (task) => {
      useReadingTaskStore.getState().upsertTask(task);
    },
  });
}

export function useSetArticleCategory() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ articleId, category }: { articleId: string; category: string }) =>
      callIpc(() => commands.setArticleCategory(articleId, category)),
    onSuccess: (_, { articleId }) => {
      void qc.invalidateQueries({ queryKey: queryKeys.reading.classification(articleId) });
      void qc.invalidateQueries({ queryKey: ["reading", "list"] });
      void qc.invalidateQueries({ queryKey: queryKeys.reading.stats() });
    },
  });
}

export function useTagGraph() {
  return useQuery({
    queryKey: queryKeys.reading.tagGraph(),
    queryFn: () => callIpc(() => commands.getTagGraph()),
  });
}

export function useTagGraphMutations() {
  const qc = useQueryClient();
  const invalidate = () => {
    void qc.invalidateQueries({ queryKey: queryKeys.reading.tagGraph() });
    void qc.invalidateQueries({ queryKey: ["reading", "list"] });
  };
  return {
    upsertAlias: useMutation({
      mutationFn: ({ alias, canonical }: { alias: string; canonical: string }) =>
        callIpc(() => commands.upsertTagAlias(alias, canonical)),
      onSuccess: invalidate,
    }),
    deleteAlias: useMutation({
      mutationFn: (alias: string) => callIpc(() => commands.deleteTagAlias(alias)),
      onSuccess: invalidate,
    }),
    upsertRelation: useMutation({
      mutationFn: ({ tag, parent }: { tag: string; parent: string }) =>
        callIpc(() => commands.upsertTagRelation(tag, parent)),
      onSuccess: invalidate,
    }),
    deleteRelation: useMutation({
      mutationFn: (tag: string) => callIpc(() => commands.deleteTagRelation(tag)),
      onSuccess: invalidate,
    }),
    generateSuggestions: useMutation({
      mutationFn: () => callIpc(() => commands.generateTagMergeSuggestions()),
      onSuccess: invalidate,
    }),
    confirmMerge: useMutation({
      mutationFn: ({ alias, canonical }: { alias: string; canonical: string }) =>
        callIpc(() => commands.confirmTagMerge(alias, canonical)),
      onSuccess: invalidate,
    }),
    rejectMerge: useMutation({
      mutationFn: ({ alias, canonical }: { alias: string; canonical: string }) =>
        callIpc(() => commands.rejectTagMerge(alias, canonical)),
      onSuccess: invalidate,
    }),
  };
}
