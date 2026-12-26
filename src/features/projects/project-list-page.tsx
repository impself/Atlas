import { useState, type FormEvent } from "react";
import { FolderKanban, Plus } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { toIpcError } from "@/lib/ipc";
import { useCreateProject, useProjects } from "./api";
import { PROJECT_KIND_LABELS, PROJECT_STATUS_LABELS } from "./project-labels";

/** 项目档案列表页：顶部单框极速新建，下方卡片网格。 */
export function ProjectListPage() {
  const projects = useProjects();
  const createProject = useCreateProject();
  const [name, setName] = useState("");
  const [formError, setFormError] = useState<string | null>(null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = name.trim();
    if (trimmed === "" || createProject.isPending) {
      return;
    }
    try {
      await createProject.mutateAsync({ name: trimmed });
      setName("");
      setFormError(null);
    } catch (err: unknown) {
      setFormError(toIpcError(err).message);
    }
  };

  return (
    <div className="flex flex-1 flex-col gap-4 overflow-y-auto p-6">
      <header className="flex items-baseline justify-between">
        <h1 className="text-xl font-semibold">项目档案</h1>
        <span className="text-sm text-muted-foreground">
          {projects.data === undefined ? "" : `${projects.data.length} 个项目`}
        </span>
      </header>

      <form onSubmit={submit} className="flex max-w-xl gap-2">
        <Input
          value={name}
          onChange={(event) => setName(event.target.value)}
          placeholder="输入项目名称，回车即可新建"
          aria-label="项目名称"
        />
        <Button type="submit" disabled={createProject.isPending || name.trim() === ""}>
          <Plus className="size-4" />
          新建项目
        </Button>
      </form>
      {formError !== null && (
        <p role="alert" className="text-sm text-destructive">
          新建失败：{formError}
        </p>
      )}

      {projects.isPending && <p className="text-sm text-muted-foreground">加载中…</p>}
      {projects.isError && (
        <p role="alert" className="text-sm text-destructive">
          项目列表加载失败：{toIpcError(projects.error).message}
        </p>
      )}
      {projects.data?.length === 0 && (
        <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed p-10 text-center text-muted-foreground">
          <FolderKanban className="size-8" />
          <p className="text-sm">还没有项目。在上面输入名称，回车即可创建第一个项目。</p>
        </div>
      )}

      <ul className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
        {projects.data?.map((project) => (
          <li key={project.id} className="flex flex-col gap-1 rounded-lg border bg-card p-4">
            <div className="flex items-start justify-between gap-2">
              <h2 className="truncate font-medium">{project.name}</h2>
              <Badge variant={project.status === "active" ? "default" : "secondary"}>
                {PROJECT_STATUS_LABELS[project.status]}
              </Badge>
            </div>
            {project.summary !== "" && (
              <p className="line-clamp-2 text-sm text-muted-foreground">{project.summary}</p>
            )}
            <p className="mt-2 text-xs text-muted-foreground">{PROJECT_KIND_LABELS[project.kind]}</p>
          </li>
        ))}
      </ul>
    </div>
  );
}
