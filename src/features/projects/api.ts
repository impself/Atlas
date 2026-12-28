import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type CreateProjectInput,
  type ExportMode,
  type ImportProjectFromFolderInput,
  type Project,
  type ProjectCard,
  type ProjectFilter,
  type ProjectFolderScan,
  type UpdateProjectInput,
} from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function listProjects(): Promise<Project[]> {
  return callIpc(() => commands.listProjects());
}

export function listProjectCards(filter: ProjectFilter): Promise<ProjectCard[]> {
  return callIpc(() => commands.listProjectCards(filter));
}

export function getProject(id: string): Promise<ProjectCard> {
  return callIpc(() => commands.getProject(id));
}

export function createProject(input: CreateProjectInput): Promise<Project> {
  return callIpc(() => commands.createProject(input));
}

export function scanProjectFolder(dirPath: string): Promise<ProjectFolderScan> {
  return callIpc(() => commands.scanProjectFolder(dirPath));
}

export function importProjectFromFolder(input: ImportProjectFromFolderInput): Promise<Project> {
  return callIpc(() => commands.importProjectFromFolder(input));
}

export function updateProject(id: string, input: UpdateProjectInput): Promise<Project> {
  return callIpc(() => commands.updateProject(id, input));
}

export function deleteProject(id: string): Promise<null> {
  return callIpc(() => commands.deleteProject(id));
}

export function previewProjectMarkdown(projectId: string, mode: ExportMode) {
  return callIpc(() => commands.previewProjectMarkdown(projectId, mode));
}

export function exportProjectMarkdown(
  projectId: string,
  mode: ExportMode,
  destPath: string,
  includeAssets: boolean,
) {
  return callIpc(() => commands.exportProjectMarkdown(projectId, mode, destPath, includeAssets));
}

export function useProjects() {
  return useQuery({
    queryKey: queryKeys.projects.list(),
    queryFn: listProjects,
  });
}

export function useProjectCards(filter: ProjectFilter) {
  return useQuery({
    queryKey: queryKeys.projects.cards(filter),
    queryFn: () => listProjectCards(filter),
  });
}

export function useProjectDetail(id: string) {
  return useQuery({
    queryKey: queryKeys.projects.detail(id),
    queryFn: () => getProject(id),
    enabled: id !== "",
  });
}

export function useCreateProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: createProject,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
  });
}

export function useImportProjectFromFolder() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: importProjectFromFolder,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.skills.all });
    },
  });
}

export function useUpdateProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: UpdateProjectInput }) =>
      updateProject(id, input),
    onSuccess: (updated, { id }) => {
      queryClient.setQueryData<ProjectCard>(queryKeys.projects.detail(id), (prev) =>
        prev ? { ...prev, project: updated } : prev,
      );
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.detail(id) });
    },
  });
}

export function useDeleteProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: deleteProject,
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: queryKeys.projects.detail(id) });
      void queryClient.invalidateQueries({ queryKey: queryKeys.projects.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.pitfalls.all });
      void queryClient.invalidateQueries({ queryKey: queryKeys.skills.all });
    },
  });
}
