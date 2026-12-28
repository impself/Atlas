import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type SaveAiConfigInput } from "@/bindings";
import { callIpc } from "@/lib/ipc";

const AI_CONFIG_KEY = ["ai", "config"] as const;

export function useAiConfig() {
  return useQuery({
    queryKey: AI_CONFIG_KEY,
    queryFn: () => callIpc(() => commands.getAiConfig()),
  });
}

export function useSaveAiConfig() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: SaveAiConfigInput) => callIpc(() => commands.saveAiConfig(input)),
    onSuccess: (next) => {
      qc.setQueryData(AI_CONFIG_KEY, next);
    },
  });
}

export function useTestAiConnection() {
  return useMutation({
    mutationFn: () => callIpc(() => commands.testAiConnection()),
  });
}

export function useAiAnalyzeProject() {
  return useMutation({
    mutationFn: ({
      projectId,
      includeLocalDocs,
    }: {
      projectId: string;
      includeLocalDocs: boolean;
    }) => callIpc(() => commands.aiAnalyzeProject(projectId, includeLocalDocs)),
  });
}

export function useAiAnalyzePitfall() {
  return useMutation({
    mutationFn: (pitfallId: string) => callIpc(() => commands.aiAnalyzePitfall(pitfallId)),
  });
}

export function useAiPolishHarvest() {
  return useMutation({
    mutationFn: (harvestId: string) => callIpc(() => commands.aiPolishHarvest(harvestId)),
  });
}

export function useAiReviewInterviewAnswer() {
  return useMutation({
    mutationFn: (questionId: string) =>
      callIpc(() => commands.aiReviewInterviewAnswer(questionId)),
  });
}

export function useAiAnalyzeNote() {
  return useMutation({
    mutationFn: (noteId: string) => callIpc(() => commands.aiAnalyzeNote(noteId)),
  });
}

export function useAiOptimizePrompt() {
  return useMutation({
    mutationFn: (promptId: string) => callIpc(() => commands.aiOptimizePrompt(promptId)),
  });
}
