import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type CreateProjectInput, type Project } from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function listProjects(): Promise<Project[]> {
  return callIpc(() => commands.listProjects());
}

export function createProject(input: CreateProjectInput): Promise<Project> {
  return callIpc(() => commands.createProject(input));
}

/** 项目列表：置顶在前，其余按最近更新排序（顺序由后端保证）。 */
export function useProjects() {
  return useQuery({
    queryKey: queryKeys.projects.all,
    queryFn: listProjects,
  });
}

/** 新建项目；成功后让项目列表缓存失效，触发重新读取。 */
export function useCreateProject() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: createProject,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: queryKeys.projects.all }),
  });
}
