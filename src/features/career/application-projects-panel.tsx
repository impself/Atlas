import { useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  ArrowUpRight,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Plus,
  Sparkles,
  Trash2,
} from "lucide-react";
import type {
  ApplicationProjectBindingInput,
  ApplicationProjectView,
  ProjectResumeVariant,
} from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { useProjects } from "@/features/projects/api";
import { ResumeJdDialog } from "@/features/projects/resume-jd-dialog";
import { useProjectResumeVariants } from "@/features/projects/resume-variants-api";
import { toIpcError } from "@/lib/ipc";
import { useSetJobApplicationProjects } from "./api";

const DEFAULT_VARIANT = "__default__";

interface ApplicationProjectsPanelProps {
  applicationId: string;
  targetRole: string;
  jdMd: string;
  projects: ApplicationProjectView[];
  onBeforeAction: () => Promise<void>;
}

/** 投递抽屉内的关联项目与简历话术作战区。 */
export function ApplicationProjectsPanel({
  applicationId,
  targetRole,
  jdMd,
  projects,
  onBeforeAction,
}: ApplicationProjectsPanelProps) {
  const navigate = useNavigate();
  const allProjectsQuery = useProjects();
  const setBindings = useSetJobApplicationProjects();

  const [addingProjectId, setAddingProjectId] = useState("");
  const [expandedIds, setExpandedIds] = useState<Record<string, boolean>>({});
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [rewriteTarget, setRewriteTarget] = useState<{
    projectId: string;
    projectName: string;
    hasLocalRepo: boolean;
  } | null>(null);
  const [error, setError] = useState<string | null>(null);

  const allProjects = allProjectsQuery.data ?? [];
  const boundSet = new Set(projects.map((p) => p.project_id));
  const availableProjects = allProjects.filter((p) => !boundSet.has(p.id));

  const toBindings = (items: ApplicationProjectView[]): ApplicationProjectBindingInput[] =>
    items.map((item) => ({
      project_id: item.project_id,
      variant_id: item.variant_id ?? null,
    }));

  const saveBindings = async (next: ApplicationProjectBindingInput[]) => {
    try {
      setError(null);
      await onBeforeAction();
      await setBindings.mutateAsync({ applicationId, projects: next });
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleAddProject = async () => {
    if (!addingProjectId) {
      return;
    }
    const next = [...toBindings(projects), { project_id: addingProjectId, variant_id: null }];
    setAddingProjectId("");
    await saveBindings(next);
  };

  const handleRemoveProject = async (projectId: string) => {
    await saveBindings(toBindings(projects).filter((p) => p.project_id !== projectId));
  };

  const handleChangeVariant = async (projectId: string, variantValue: string) => {
    const nextVariantId = variantValue === DEFAULT_VARIANT ? null : variantValue;
    await saveBindings(
      toBindings(projects).map((item) =>
        item.project_id === projectId ? { ...item, variant_id: nextVariantId } : item,
      ),
    );
  };

  const handleVariantSaved = async (projectId: string, saved: ProjectResumeVariant) => {
    await saveBindings(
      toBindings(projects).map((item) =>
        item.project_id === projectId ? { ...item, variant_id: saved.id } : item,
      ),
    );
  };

  const handleCopyResume = async (projectId: string, text: string) => {
    if (text.trim() === "") {
      return;
    }
    try {
      await navigator.clipboard.writeText(text.trim());
      setCopiedId(projectId);
      window.setTimeout(() => setCopiedId((cur) => (cur === projectId ? null : cur)), 1500);
    } catch {
      setError("复制失败，请展开后手动复制");
    }
  };

  const handleJumpInterview = async (projectId: string) => {
    await onBeforeAction();
    navigate(`/projects/${projectId}?tab=interview`);
  };

  return (
    <section className="flex flex-col gap-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-xs font-semibold">关联项目与简历描述</h3>
        {availableProjects.length > 0 && (
          <div className="flex items-center gap-1.5">
            <Select value={addingProjectId} onValueChange={setAddingProjectId}>
              <SelectTrigger aria-label="选择要关联的项目" className="h-7 min-w-36 text-xs">
                <SelectValue placeholder="添加关联项目" />
              </SelectTrigger>
              <SelectContent>
                {availableProjects.map((project) => (
                  <SelectItem key={project.id} value={project.id}>
                    {project.name}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={!addingProjectId || setBindings.isPending}
              onClick={() => void handleAddProject()}
            >
              <Plus className="size-3" />
              绑定
            </Button>
          </div>
        )}
      </div>

      {error !== null && (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      )}

      {projects.length === 0 ? (
        <p className="rounded-md border border-dashed px-3 py-3 text-xs text-muted-foreground">
          暂未关联项目。绑定后可在此直接核对所投版本的项目描述，或带入本岗 JD 改写新版本。
        </p>
      ) : (
        <div className="flex flex-col gap-2">
          {projects.map((project) => {
            const meta = allProjects.find((item) => item.id === project.project_id);
            const hasLocalRepo = (meta?.local_repo_path ?? "").trim() !== "";
            const expanded = expandedIds[project.project_id] === true;
            return (
              <BoundProjectCard
                key={project.project_id}
                project={project}
                expanded={expanded}
                copied={copiedId === project.project_id}
                busy={setBindings.isPending}
                onToggleExpand={() =>
                  setExpandedIds((prev) => ({
                    ...prev,
                    [project.project_id]: !expanded,
                  }))
                }
                onCopy={() => void handleCopyResume(project.project_id, project.resolved_resume_md)}
                onChangeVariant={(value) => void handleChangeVariant(project.project_id, value)}
                onRewrite={() => {
                  void onBeforeAction().then(() =>
                    setRewriteTarget({
                      projectId: project.project_id,
                      projectName: project.project_name,
                      hasLocalRepo,
                    }),
                  );
                }}
                onGoInterview={() => void handleJumpInterview(project.project_id)}
                onRemove={() => void handleRemoveProject(project.project_id)}
              />
            );
          })}
        </div>
      )}

      {rewriteTarget && (
        <ResumeJdDialog
          open={rewriteTarget !== null}
          onOpenChange={(next) => {
            if (!next) {
              setRewriteTarget(null);
            }
          }}
          projectId={rewriteTarget.projectId}
          projectName={rewriteTarget.projectName}
          hasLocalRepo={rewriteTarget.hasLocalRepo}
          initialTargetRole={targetRole}
          initialJdText={jdMd}
          onBeforeRun={onBeforeAction}
          onSaved={(saved) => {
            void handleVariantSaved(rewriteTarget.projectId, saved);
          }}
        />
      )}
    </section>
  );
}

function BoundProjectCard({
  project,
  expanded,
  copied,
  busy,
  onToggleExpand,
  onCopy,
  onChangeVariant,
  onRewrite,
  onGoInterview,
  onRemove,
}: {
  project: ApplicationProjectView;
  expanded: boolean;
  copied: boolean;
  busy: boolean;
  onToggleExpand: () => void;
  onCopy: () => void;
  onChangeVariant: (value: string) => void;
  onRewrite: () => void;
  onGoInterview: () => void;
  onRemove: () => void;
}) {
  const variantsQuery = useProjectResumeVariants(project.project_id);
  const variants = variantsQuery.data ?? [];
  const selectValue = project.variant_id ?? DEFAULT_VARIANT;

  return (
    <div className="flex flex-col gap-2 rounded-lg border bg-card p-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <span className="truncate font-semibold text-foreground">{project.project_name}</span>
          {project.variant_label && (
            <Badge variant="secondary" className="max-w-36 truncate text-[10px] font-normal">
              {project.variant_label}
            </Badge>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-1">
          <Button type="button" size="xs" variant="outline" onClick={onRewrite}>
            <Sparkles className="size-3" />
            按本岗 JD 改写
          </Button>
          <Button type="button" size="xs" variant="ghost" onClick={onGoInterview}>
            去备战
            <ArrowUpRight className="size-3" />
          </Button>
          <Button
            type="button"
            size="icon-xs"
            variant="ghost"
            aria-label={`移除关联项目 ${project.project_name}`}
            disabled={busy}
            className="text-muted-foreground hover:text-destructive"
            onClick={onRemove}
          >
            <Trash2 className="size-3" />
          </Button>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <Select value={selectValue} onValueChange={onChangeVariant} disabled={busy}>
          <SelectTrigger aria-label={`${project.project_name} 简历版本`} className="h-7 min-w-44 text-xs">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={DEFAULT_VARIANT}>跟随项目默认版本</SelectItem>
            {variants.map((variant) => (
              <SelectItem key={variant.id} value={variant.id}>
                {variant.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>

        <Button type="button" size="xs" variant="ghost" onClick={onToggleExpand}>
          {expanded ? <ChevronDown className="size-3" /> : <ChevronRight className="size-3" />}
          {expanded ? "收起话术" : "展开所投话术"}
        </Button>

        <Button
          type="button"
          size="xs"
          variant="ghost"
          disabled={project.resolved_resume_md.trim() === ""}
          onClick={onCopy}
        >
          {copied ? <Check className="size-3 text-emerald-600" /> : <Copy className="size-3" />}
          {copied ? "已复制" : "复制"}
        </Button>
      </div>

      {expanded && (
        <pre className="whitespace-pre-wrap rounded-md border bg-background p-2.5 font-sans text-xs leading-relaxed text-foreground">
          {project.resolved_resume_md.trim() || "该项目暂未填写简历描述，可点击「按本岗 JD 改写」生成。"}
        </pre>
      )}
    </div>
  );
}
