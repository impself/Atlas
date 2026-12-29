import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type ApplicationProjectBindingInput,
  type CreateInterviewRoundInput,
  type CreateJobApplicationInput,
  type JobApplicationDetail,
  type JobApplicationFilter,
  type UpdateInterviewRoundInput,
  type UpdateJobApplicationInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useJobApplications(filter: JobApplicationFilter) {
  return useQuery({
    queryKey: queryKeys.career.list(filter),
    queryFn: () => callIpc(() => commands.listJobApplications(filter)),
  });
}

export function useJobApplicationDetail(id: string) {
  return useQuery({
    queryKey: queryKeys.career.detail(id),
    queryFn: () => callIpc(() => commands.getJobApplication(id)),
    enabled: id !== "",
  });
}

export function useProjectApplications(projectId: string) {
  return useQuery({
    queryKey: queryKeys.career.projectBacklinks(projectId),
    queryFn: () => callIpc(() => commands.listProjectApplications(projectId)),
    enabled: projectId !== "",
  });
}

export function useCreateJobApplication() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateJobApplicationInput) =>
      callIpc(() => commands.createJobApplication(input)),
    onSuccess: (created) => {
      qc.setQueryData<JobApplicationDetail>(queryKeys.career.detail(created.id), created);
      void qc.invalidateQueries({ queryKey: queryKeys.career.all });
    },
  });
}

export function useUpdateJobApplication() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateJobApplicationInput }) =>
      callIpc(() => commands.updateJobApplication(id, input)),
    onSuccess: (updated) => {
      qc.setQueryData<JobApplicationDetail>(queryKeys.career.detail(updated.id), updated);
      void qc.invalidateQueries({ queryKey: ["career", "list"] });
      void qc.invalidateQueries({ queryKey: ["career", "project-backlinks"] });
    },
  });
}

export function useSetJobApplicationProjects() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      applicationId,
      projects,
    }: {
      applicationId: string;
      projects: ApplicationProjectBindingInput[];
    }) => callIpc(() => commands.setJobApplicationProjects(applicationId, projects)),
    onSuccess: (updated) => {
      qc.setQueryData<JobApplicationDetail>(queryKeys.career.detail(updated.id), updated);
      void qc.invalidateQueries({ queryKey: queryKeys.career.all });
    },
  });
}

export function useDeleteJobApplication() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteJobApplication(id)),
    onSuccess: (_, id) => {
      qc.removeQueries({ queryKey: queryKeys.career.detail(id) });
      void qc.invalidateQueries({ queryKey: queryKeys.career.all });
      void qc.invalidateQueries({ queryKey: queryKeys.links.all });
    },
  });
}

export function useCreateInterviewRound() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateInterviewRoundInput) =>
      callIpc(() => commands.createInterviewRound(input)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.career.all });
    },
  });
}

export function useUpdateInterviewRound() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateInterviewRoundInput }) =>
      callIpc(() => commands.updateInterviewRound(id, input)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.career.all });
    },
  });
}

export function useDeleteInterviewRound() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteInterviewRound(id)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.career.all });
      void qc.invalidateQueries({ queryKey: queryKeys.links.all });
    },
  });
}

export function useCreateRoundInterviewNote() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      roundId,
      customTitle,
    }: {
      roundId: string;
      customTitle: string | null;
    }) => callIpc(() => commands.createRoundInterviewNote(roundId, customTitle)),
    onSuccess: (note) => {
      qc.setQueryData(queryKeys.kb.detail(note.id), note);
      void qc.invalidateQueries({ queryKey: queryKeys.career.all });
      void qc.invalidateQueries({ queryKey: queryKeys.kb.all });
      void qc.invalidateQueries({ queryKey: queryKeys.links.all });
    },
  });
}

export function useBindRoundExistingNote() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ roundId, noteId }: { roundId: string; noteId: string }) =>
      callIpc(() => commands.bindRoundExistingNote(roundId, noteId)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.career.all });
      void qc.invalidateQueries({ queryKey: queryKeys.links.all });
    },
  });
}

export function useUnbindRoundNote() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (roundId: string) => callIpc(() => commands.unbindRoundNote(roundId)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.career.all });
      void qc.invalidateQueries({ queryKey: queryKeys.links.all });
    },
  });
}
