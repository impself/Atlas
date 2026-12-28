import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type CreateSkillInput,
  type SkillEvidence,
  type UpdateSkillInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function useSkills() {
  return useQuery({
    queryKey: queryKeys.skills.list(),
    queryFn: () => callIpc(() => commands.listSkills()),
  });
}

export function useSkillEvidence(skillId: string | null) {
  return useQuery({
    queryKey: queryKeys.skills.evidence(skillId ?? ""),
    queryFn: () => callIpc(() => commands.getSkillEvidence(skillId ?? "")),
    enabled: skillId !== null && skillId !== "",
  });
}

function invalidateSkillGraph(queryClient: ReturnType<typeof useQueryClient>) {
  void queryClient.invalidateQueries({ queryKey: queryKeys.skills.all });
  void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
  void queryClient.invalidateQueries({ queryKey: queryKeys.pitfalls.all });
}

export function useCreateSkill() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateSkillInput) => callIpc(() => commands.createSkill(input)),
    onSuccess: () => invalidateSkillGraph(queryClient),
  });
}

export function useUpdateSkill() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateSkillInput }) =>
      callIpc(() => commands.updateSkill(id, input)),
    onSuccess: (updated) => {
      queryClient.setQueryData<SkillEvidence>(queryKeys.skills.evidence(updated.id), (prev) =>
        prev ? { ...prev, skill: updated } : prev,
      );
      invalidateSkillGraph(queryClient);
    },
  });
}

export function useDeleteSkill() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteSkill(id)),
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: queryKeys.skills.evidence(id) });
      invalidateSkillGraph(queryClient);
    },
  });
}

export function useMergeSkills() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ sourceId, targetId }: { sourceId: string; targetId: string }) =>
      callIpc(() => commands.mergeSkills(sourceId, targetId)),
    onSuccess: () => invalidateSkillGraph(queryClient),
  });
}

export function useBindSkillToProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      projectId,
      skillId,
      roleNote,
    }: {
      projectId: string;
      skillId: string;
      roleNote: string;
    }) => callIpc(() => commands.bindSkillToProject(projectId, skillId, roleNote)),
    onSuccess: () => invalidateSkillGraph(queryClient),
  });
}

export function useCreateAndBindSkill() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      projectId,
      name,
      roleNote,
    }: {
      projectId: string;
      name: string;
      roleNote: string;
    }) => callIpc(() => commands.createAndBindSkill(projectId, name, roleNote)),
    onSuccess: () => invalidateSkillGraph(queryClient),
  });
}

export function useUnbindSkillFromProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ projectId, skillId }: { projectId: string; skillId: string }) =>
      callIpc(() => commands.unbindSkillFromProject(projectId, skillId)),
    onSuccess: () => invalidateSkillGraph(queryClient),
  });
}

export function useUpdateProjectSkillNote() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      projectId,
      skillId,
      roleNote,
    }: {
      projectId: string;
      skillId: string;
      roleNote: string;
    }) => callIpc(() => commands.updateProjectSkillNote(projectId, skillId, roleNote)),
    onSuccess: () => invalidateSkillGraph(queryClient),
  });
}
