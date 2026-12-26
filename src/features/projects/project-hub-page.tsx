import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router-dom";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowLeft,
  Download,
  ExternalLink,
  FolderOpen,
  Pin,
  Trash2,
} from "lucide-react";
import { commands, type Project, type ProjectKind, type ProjectStatus } from "@/bindings";
import { MarkdownEditor } from "@/components/editor/markdown-editor";
import { SaveIndicator } from "@/components/save-indicator";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { ProjectDecisionsTab } from "@/features/decisions/project-decisions-tab";
import { ProjectHarvestsTab } from "@/features/harvests/project-harvests-tab";
import { ProjectPitfallsTab } from "@/features/pitfalls/project-pitfalls-tab";
import { useAutoSave } from "@/hooks/use-auto-save";
import { callIpc, toIpcError } from "@/lib/ipc";
import { SELECT_CLASS } from "@/lib/labels";
import { useDeleteProject, useProjectDetail, useUpdateProject } from "./api";
import { ExportDialog } from "./export-dialog";
import { PROJECT_KIND_LABELS, PROJECT_STATUS_LABELS } from "./project-labels";
import { SkillBar } from "./skill-bar";

interface ProjectDraft {
  name: string;
  summary: string;
  overview_md: string;
  status: ProjectStatus;
  kind: ProjectKind;
  pinned: boolean;
  start_date: string;
  end_date: string;
  repo_url: string;
  local_repo_path: string;
  demo_url: string;
}

function toDraft(p: Project): ProjectDraft {
  return {
    name: p.name,
    summary: p.summary,
    overview_md: p.overview_md,
    status: p.status,
    kind: p.kind,
    pinned: p.pinned,
    start_date: p.start_date ?? "",
    end_date: p.end_date ?? "",
    repo_url: p.repo_url ?? "",
    local_repo_path: p.local_repo_path ?? "",
    demo_url: p.demo_url ?? "",
  };
}

/** 项目工作台详情页：顶部头栏 + 技术栈绑定条 + 4 个平级 Tab + 三层防丢自动保存。 */
export function ProjectHubPage() {
  const { projectId = "" } = useParams();
  const [searchParams, setSearchParams] = useSearchParams();
  const navigate = useNavigate();

  const detail = useProjectDetail(projectId);
  const updateProject = useUpdateProject();
  const deleteProject = useDeleteProject();

  const [draft, setDraft] = useState<ProjectDraft | null>(null);
  const [exportOpen, setExportOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  const tab = searchParams.get("tab") ?? "overview";
  const drawerId = searchParams.get("drawer");

  const onSave = useCallback(
    async (entityId: string, payload: ProjectDraft) => {
      await updateProject.mutateAsync({ id: entityId, input: payload });
    },
    [updateProject],
  );

  const autoSave = useAutoSave<ProjectDraft>({
    dirtyKey: `project:${projectId}`,
    onSave,
  });

  const hydratedIdRef = useRef<string | null>(null);
  const loadedProject = detail.data?.project ?? null;
  useEffect(() => {
    if (!loadedProject) {
      hydratedIdRef.current = null;
      return;
    }
    if (hydratedIdRef.current !== loadedProject.id) {
      hydratedIdRef.current = loadedProject.id;
      setDraft(toDraft(loadedProject));
    }
  }, [loadedProject]);

  const patch = (partial: Partial<ProjectDraft>) => {
    if (!draft || projectId === "") {
      return;
    }
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(projectId, next);
  };

  const handleOpenLocalRepo = async () => {
    if (!draft?.local_repo_path.trim()) {
      return;
    }
    try {
      setActionError(null);
      await callIpc(() => commands.openLocalPath(draft.local_repo_path.trim()));
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleDelete = async () => {
    try {
      await deleteProject.mutateAsync(projectId);
      setConfirmDelete(false);
      navigate("/projects", { replace: true });
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  if (detail.isPending) {
    return <div className="p-6 text-sm text-muted-foreground">正在加载项目…</div>;
  }
  if (detail.isError || !detail.data || !draft) {
    return (
      <div className="flex flex-col items-start gap-3 p-6">
        <p className="text-sm text-destructive">
          无法加载项目：{detail.error ? toIpcError(detail.error).message : "项目不存在"}
        </p>
        <Button variant="outline" size="sm" onClick={() => navigate("/projects")}>
          返回项目列表
        </Button>
      </div>
    );
  }

  return (
    <div className="flex flex-1 flex-col gap-4 overflow-y-auto p-6">
      <header className="flex flex-col gap-3 border-b pb-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex min-w-0 flex-1 items-center gap-2">
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="返回项目列表"
              onClick={() => navigate("/projects")}
            >
              <ArrowLeft className="size-4" />
            </Button>
            <Input
              value={draft.name}
              onChange={(e) => patch({ name: e.target.value })}
              className="h-9 max-w-md border-transparent px-2 text-lg font-semibold shadow-none hover:border-input focus-visible:border-ring"
              aria-label="项目标题"
            />
            <select
              aria-label="项目状态"
              className={SELECT_CLASS}
              value={draft.status}
              onChange={(e) => patch({ status: e.target.value as ProjectStatus })}
            >
              {(Object.keys(PROJECT_STATUS_LABELS) as ProjectStatus[]).map((s) => (
                <option key={s} value={s}>
                  {PROJECT_STATUS_LABELS[s]}
                </option>
              ))}
            </select>
            <SaveIndicator state={autoSave.saveState} error={autoSave.saveError} />
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <Button
              variant={draft.pinned ? "secondary" : "outline"}
              size="sm"
              onClick={() => patch({ pinned: !draft.pinned })}
            >
              <Pin className={`size-3.5 ${draft.pinned ? "text-amber-500" : ""}`} />
              {draft.pinned ? "已置顶" : "置顶"}
            </Button>
            {draft.repo_url.startsWith("http") && (
              <Button variant="outline" size="sm" onClick={() => void openUrl(draft.repo_url)}>
                <ExternalLink className="size-3.5" />
                仓库
              </Button>
            )}
            {draft.demo_url.startsWith("http") && (
              <Button variant="outline" size="sm" onClick={() => void openUrl(draft.demo_url)}>
                <ExternalLink className="size-3.5" />
                Demo
              </Button>
            )}
            {draft.local_repo_path.trim() !== "" && (
              <Button variant="outline" size="sm" onClick={() => void handleOpenLocalRepo()}>
                <FolderOpen className="size-3.5" />
                本地目录
              </Button>
            )}
            <Button variant="outline" size="sm" onClick={() => setExportOpen(true)}>
              <Download className="size-3.5" />
              导出
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="删除项目"
              title="删除项目"
              className="text-muted-foreground hover:text-destructive"
              onClick={() => setConfirmDelete(true)}
            >
              <Trash2 className="size-4" />
            </Button>
          </div>
        </div>

        <SkillBar projectId={projectId} boundSkills={detail.data.skills} />
        {actionError !== null && <p className="text-xs text-destructive">{actionError}</p>}
      </header>

      <Tabs
        value={tab}
        onValueChange={(nextTab) => {
          setSearchParams({ tab: nextTab }, { replace: true });
        }}
      >
        <TabsList>
          <TabsTrigger value="overview">概览</TabsTrigger>
          <TabsTrigger value="pitfalls">踩坑库 ({detail.data.pitfall_count})</TabsTrigger>
          <TabsTrigger value="decisions">架构决策 ({detail.data.decision_count})</TabsTrigger>
          <TabsTrigger value="harvests">收获与里程碑 ({detail.data.harvest_count})</TabsTrigger>
        </TabsList>

        <TabsContent value="overview" className="flex flex-col gap-4 pt-2">
          <div className="grid grid-cols-1 gap-3 rounded-lg border bg-card p-4 md:grid-cols-2 lg:grid-cols-3">
            <div className="flex flex-col gap-1 md:col-span-2 lg:col-span-3">
              <Label htmlFor="project-summary">一句话简介</Label>
              <Input
                id="project-summary"
                value={draft.summary}
                onChange={(e) => patch({ summary: e.target.value })}
                placeholder="用一句话概括该项目解决的问题与核心产出"
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label>项目定位</Label>
              <select
                className={SELECT_CLASS}
                value={draft.kind}
                onChange={(e) => patch({ kind: e.target.value as ProjectKind })}
              >
                {(Object.keys(PROJECT_KIND_LABELS) as ProjectKind[]).map((k) => (
                  <option key={k} value={k}>
                    {PROJECT_KIND_LABELS[k]}
                  </option>
                ))}
              </select>
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="project-start">开始日期</Label>
              <Input
                id="project-start"
                type="date"
                className="h-8 text-xs"
                value={draft.start_date}
                onChange={(e) => patch({ start_date: e.target.value })}
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="project-end">结束日期</Label>
              <Input
                id="project-end"
                type="date"
                className="h-8 text-xs"
                value={draft.end_date}
                onChange={(e) => patch({ end_date: e.target.value })}
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="project-repo">线上仓库 URL</Label>
              <Input
                id="project-repo"
                className="h-8 text-xs"
                value={draft.repo_url}
                onChange={(e) => patch({ repo_url: e.target.value })}
                placeholder="https://github.com/..."
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="project-local">本地代码目录（可选）</Label>
              <Input
                id="project-local"
                className="h-8 text-xs"
                value={draft.local_repo_path}
                onChange={(e) => patch({ local_repo_path: e.target.value })}
                placeholder="D:\projects\my-app"
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="project-demo">Demo / 线上地址</Label>
              <Input
                id="project-demo"
                className="h-8 text-xs"
                value={draft.demo_url}
                onChange={(e) => patch({ demo_url: e.target.value })}
                placeholder="https://..."
              />
            </div>
          </div>

          <section className="flex flex-col gap-1.5">
            <Label>架构与目标（GFM Markdown 单一真源，支持直接粘贴截图）</Label>
            <MarkdownEditor
              docKey={`project:${projectId}:overview`}
              value={draft.overview_md}
              onChange={(overview_md) => patch({ overview_md })}
            />
          </section>
        </TabsContent>

        <TabsContent value="pitfalls" className="pt-2">
          <ProjectPitfallsTab projectId={projectId} initialDrawerId={tab === "pitfalls" ? drawerId : null} />
        </TabsContent>

        <TabsContent value="decisions" className="pt-2">
          <ProjectDecisionsTab projectId={projectId} initialDrawerId={tab === "decisions" ? drawerId : null} />
        </TabsContent>

        <TabsContent value="harvests" className="pt-2">
          <ProjectHarvestsTab projectId={projectId} initialDrawerId={tab === "harvests" ? drawerId : null} />
        </TabsContent>
      </Tabs>

      <ExportDialog
        projectId={projectId}
        projectName={draft.name}
        open={exportOpen}
        onOpenChange={setExportOpen}
      />

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="删除项目"
        description={`将一并删除「${draft.name}」名下的全部踩坑、架构决策、收获记录及其全文索引，且无法恢复。`}
        confirmLabel="彻底删除"
        destructive
        pending={deleteProject.isPending}
        onConfirm={handleDelete}
      />
    </div>
  );
}
