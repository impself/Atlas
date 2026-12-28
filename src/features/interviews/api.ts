import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type CreateInterviewQuestionInput,
  type InterviewQuestion,
  type InterviewQuestionFilter,
  type UpdateInterviewQuestionInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useInterviewQuestions(filter: InterviewQuestionFilter) {
  return useQuery({
    queryKey: queryKeys.interviews.list(filter),
    queryFn: () => callIpc(() => commands.listInterviewQuestions(filter)),
    enabled: filter.project_id !== "",
  });
}

export function useInterviewQuestionDetail(id: string) {
  return useQuery({
    queryKey: queryKeys.interviews.detail(id),
    queryFn: () => callIpc(() => commands.getInterviewQuestion(id)),
    enabled: id !== "",
  });
}

function invalidateInterviews(queryClient: ReturnType<typeof useQueryClient>) {
  void queryClient.invalidateQueries({ queryKey: queryKeys.interviews.all });
  void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
}

export function useCreateInterviewQuestion() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateInterviewQuestionInput) =>
      callIpc(() => commands.createInterviewQuestion(input)),
    onSuccess: () => invalidateInterviews(queryClient),
  });
}

export function useUpdateInterviewQuestion() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateInterviewQuestionInput }) =>
      callIpc(() => commands.updateInterviewQuestion(id, input)),
    onSuccess: (updated) => {
      queryClient.setQueryData(queryKeys.interviews.detail(updated.id), updated);
      queryClient.setQueriesData<InterviewQuestion[]>(
        { queryKey: queryKeys.interviews.all },
        (prev) =>
          Array.isArray(prev)
            ? prev.map((item) => (item.id === updated.id ? updated : item))
            : prev,
      );
      invalidateInterviews(queryClient);
    },
  });
}

export function useDeleteInterviewQuestion() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteInterviewQuestion(id)),
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: queryKeys.interviews.detail(id) });
      invalidateInterviews(queryClient);
    },
  });
}
