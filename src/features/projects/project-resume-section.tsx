import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  ArrowUpRight,
  BriefcaseBusiness,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Plus,
  Sparkles,
  Star,
  Trash2,
} from "lucide-react";
import type { ProjectResumeVariant } from "@/bindings";
import { SaveIndicator } from "@/components/save-indicator";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAutoSave } from "@/hooks/use-auto-save";
import { toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { useProjectApplications } from "@/features/career/api";
import {
  JOB_STATUS_BADGE_CLASSES,
  JOB_STATUS_LABELS,
} from "@/features/career/career-labels";
import { ResumeJdDialog } from "./resume-jd-dialog";
import {
  useDeleteResumeVariant,
  useProjectResumeVariants,
  useSaveResumeVariant,
  useSetActiveResumeVariant,
  useUpdateResumeVariant,
} from "./resume-variants-api";
import { VisibleProjectEditor } from "./visible-project-editor";

interface ProjectResumeSectionProps {
  projectId: string;
  projectName: string;
  hasLocalRepo: boolean;
  legacyResumeMd: string;
  onLegacyResumeChange: (nextMd: string) => void;
  /** 当多版本主版本内容或选中切换发生变化时，同步更新父级内存中的 resume_md 镜像，防跨组件覆盖回滚。 */
  onSyncResumeMirror: (nextActiveMd: string) => void;
  onBeforeGenerate?: () => Promise<void>;
}

interface VariantDraft {
  label: string;
  target_role: string;
  content_md: string;
}

/**
 * 项目概览页「简历项目描述」多版本管理区：
 * - 无版本时无缝兼容原有 `projects.resume_md` 编辑与复制，并可直接「按 JD 生成」或一键另存为版本；
 * - 有版本时提供标签页切换、三层防丢自动保存、重命名、设为默认（镜像到 projects.resume_md）、删除与 JD 诊断查看。
 */
export function ProjectResumeSection({
  projectId,
  projectName,
  hasLocalRepo,
  legacyResumeMd,
  onLegacyResumeChange,
  onSyncResumeMirror,
  onBeforeGenerate,
}: ProjectResumeSectionProps) {
  const navigate = useNavigate();
  const listQuery = useProjectResumeVariants(projectId);
  const applicationsQuery = useProjectApplications(projectId);
  const saveVariant = useSaveResumeVariant(projectId);
  const updateVariant = useUpdateResumeVariant(projectId);
  const setActive = useSetActiveResumeVariant(projectId);
  const deleteVariant = useDeleteResumeVariant(projectId);

  const variants = listQuery.data ?? [];
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState<VariantDraft | null>(null);
  const [jdOpen, setJdOpen] = useState(false);
  const [showMeta, setShowMeta] = useState(false);
  const [copied, setCopied] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<ProjectResumeVariant | null>(null);
  const [error, setError] = useState<string | null>(null);

  const activeSelection =
    variants.find((v) => v.id === selectedId) ??
    variants.find((v) => v.is_active) ??
    variants[0] ??
    null;

  const onSave = useCallback(
    async (entityId: string, payload: VariantDraft) => {
      const updated = await updateVariant.mutateAsync({
        id: entityId,
        input: {
          label: payload.label,
          target_role: payload.target_role,
          content_md: payload.content_md,
        },
      });
      if (updated.is_active) {
        onSyncResumeMirror(updated.content_md);
      }
    },
    [onSyncResumeMirror, updateVariant],
  );

  const autoSave = useAutoSave<VariantDraft>({
    dirtyKey: activeSelection ? `resume-variant:${activeSelection.id}` : `resume-variant:none`,
    onSave,
  });

  const hydratedIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (!activeSelection) {
      hydratedIdRef.current = null;
      setDraft(null);
      return;
    }
    if (hydratedIdRef.current !== activeSelection.id) {
      hydratedIdRef.current = activeSelection.id;
      setSelectedId(activeSelection.id);
      setDraft({
        label: activeSelection.label,
        target_role: activeSelection.target_role,
        content_md: activeSelection.content_md,
      });
    }
  }, [activeSelection]);

  const handleSelectVariant = async (next: ProjectResumeVariant) => {
    if (activeSelection && next.id === activeSelection.id) {
      return;
    }
    await autoSave.flushNow();
    hydratedIdRef.current = next.id;
    setSelectedId(next.id);
    setDraft({
      label: next.label,
      target_role: next.target_role,
      content_md: next.content_md,
    });
    setShowMeta(false);
    setError(null);
  };

  const patchVariant = (partial: Partial<VariantDraft>) => {
    if (!draft || !activeSelection) {
      return;
    }
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(activeSelection.id, next, projectId);
  };

  const handleCopy = async () => {
    const text = activeSelection ? (draft?.content_md ?? activeSelection.content_md) : legacyResumeMd;
    if (!text.trim()) {
      return;
    }
    try {
      await navigator.clipboard.writeText(text.trim());
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setError("复制失败，请手动全选复制");
    }
  };

  const handleSaveLegacyAsVariant = async () => {
    const content = legacyResumeMd.trim();
    if (!content) {
      return;
    }
    try {
      setError(null);
      const saved = await saveVariant.mutateAsync({
        project_id: projectId,
        label: "通用版",
        target_role: "",
        jd_text: "",
        focus_angle: "general",
        content_md: content,
        set_active: true,
      });
      hydratedIdRef.current = saved.id;
      setSelectedId(saved.id);
      setDraft({
        label: saved.label,
        target_role: saved.target_role,
        content_md: saved.content_md,
      });
      onSyncResumeMirror(saved.content_md);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleSetActive = async (target: ProjectResumeVariant) => {
    try {
      setError(null);
      await autoSave.flushNow();
      const updated = await setActive.mutateAsync(target.id);
      onSyncResumeMirror(updated.content_md);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleConfirmDelete = async () => {
    if (!deleteTarget) {
      return;
    }
    try {
      setError(null);
      const deletedId = deleteTarget.id;
      const wasActive = deleteTarget.is_active;
      const remaining = variants.filter((v) => v.id !== deletedId);
      await deleteVariant.mutateAsync(deletedId);
      autoSave.cancel();
      setDeleteTarget(null);
      if (wasActive) {
        onSyncResumeMirror(remaining[0]?.content_md ?? "");
      }
      if (selectedId === deletedId) {
        hydratedIdRef.current = null;
        setSelectedId(remaining[0]?.id ?? null);
      }
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleVariantSavedFromDialog = (saved: ProjectResumeVariant) => {
    hydratedIdRef.current = saved.id;
    setSelectedId(saved.id);
    setDraft({
      label: saved.label,
      target_role: saved.target_role,
      content_md: saved.content_md,
    });
    if (saved.is_active) {
      onSyncResumeMirror(saved.content_md);
    }
  };

  const summary = activeSelection?.match_summary;
  const hasDiagnostics =
    (summary?.jd_keywords_matched?.length ?? 0) > 0 ||
    (summary?.jd_gaps?.length ?? 0) > 0 ||
    (summary?.missing_metrics?.length ?? 0) > 0;

  return (
    <section className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Label>简历项目描述（支持按岗位 JD 生成并维护多版本）</Label>
          {activeSelection && <SaveIndicator state={autoSave.saveState} error={autoSave.saveError} />}
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {variants.length === 0 && legacyResumeMd.trim() !== "" && (
            <Button
              type="button"
              variant="outline"
              size="xs"
              disabled={saveVariant.isPending}
              onClick={() => void handleSaveLegacyAsVariant()}
            >
              <Plus className="size-3" />
              存为首个版本
            </Button>
          )}
          <Button type="button" variant="outline" size="xs" onClick={() => setJdOpen(true)}>
            <Sparkles className="size-3" />
            按 JD 生成
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="xs"
            disabled={
              activeSelection
                ? (draft?.content_md ?? activeSelection.content_md).trim() === ""
                : legacyResumeMd.trim() === ""
            }
            onClick={() => void handleCopy()}
          >
            {copied ? <Check className="size-3 text-emerald-600" /> : <Copy className="size-3" />}
            {copied ? "已复制" : "复制"}
          </Button>
        </div>
      </div>

      {error && <p className="text-xs text-destructive">{error}</p>}

      {variants.length === 0 ? (
        <VisibleProjectEditor
          docKey={`project:${projectId}:resume`}
          value={legacyResumeMd}
          onChange={onLegacyResumeChange}
          placeholder="点击右上角「按 JD 生成」自动产出符合 STAR 法则的大厂多版本项目描述，或在此直接编辑…"
          compact
        />
      ) : (
        activeSelection &&
        draft && (
          <div className="flex flex-col gap-2 rounded-lg border bg-card/50 p-3">
            <div className="flex flex-wrap items-center gap-1.5">
              {variants.map((v) => (
                <button
                  key={v.id}
                  type="button"
                  onClick={() => void handleSelectVariant(v)}
                  className={cn(
                    "inline-flex items-center gap-1 rounded-md border px-2.5 py-1 text-xs transition-colors",
                    v.id === activeSelection.id
                      ? "border-primary bg-primary/10 font-medium text-foreground"
                      : "bg-background text-muted-foreground hover:border-ring hover:text-foreground",
                  )}
                >
                  {v.is_active && <Star className="size-3 fill-amber-400 text-amber-500" />}
                  <span className="max-w-44 truncate">{v.label}</span>
                </button>
              ))}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 border-t pt-2 text-xs">
              <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
                <Input
                  aria-label="版本名称"
                  className="h-7 w-44 text-xs"
                  value={draft.label}
                  onChange={(e) => patchVariant({ label: e.target.value })}
                />
                {draft.target_role && (
                  <Badge variant="secondary" className="text-[11px] font-normal">
                    {draft.target_role}
                  </Badge>
                )}
                {activeSelection.is_active ? (
                  <Badge variant="outline" className="text-[11px] font-normal text-amber-600">
                    默认主版本（同步导出）
                  </Badge>
                ) : (
                  <Button
                    type="button"
                    size="xs"
                    variant="outline"
                    disabled={setActive.isPending}
                    onClick={() => void handleSetActive(activeSelection)}
                  >
                    <Star className="size-3" />
                    设为默认
                  </Button>
                )}
              </div>

              <div className="flex items-center gap-1.5">
                {hasDiagnostics && (
                  <Button
                    type="button"
                    size="xs"
                    variant="ghost"
                    onClick={() => setShowMeta((v) => !v)}
                  >
                    {showMeta ? <ChevronDown className="size-3" /> : <ChevronRight className="size-3" />}
                    JD 诊断
                  </Button>
                )}
                <Button
                  type="button"
                  size="icon-sm"
                  variant="ghost"
                  aria-label="删除此简历版本"
                  className="text-muted-foreground hover:text-destructive"
                  onClick={() => setDeleteTarget(activeSelection)}
                >
                  <Trash2 className="size-3.5" />
                </Button>
              </div>
            </div>

            {showMeta && summary && (
              <div className="space-y-2 rounded-md border border-dashed bg-muted/20 p-2.5 text-[11px]">
                {summary.rationale && (
                  <p className="text-muted-foreground">包装策略：{summary.rationale}</p>
                )}
                {(summary.jd_keywords_matched?.length ?? 0) > 0 && (
                  <div className="flex flex-wrap items-center gap-1">
                    <span className="text-muted-foreground">已匹配 JD：</span>
                    {(summary.jd_keywords_matched ?? []).map((k, i) => (
                      <Badge key={i} variant="secondary" className="text-[10px] font-normal">
                        {k}
                      </Badge>
                    ))}
                  </div>
                )}
                {(summary.missing_metrics?.length ?? 0) > 0 && (
                  <div>
                    <span className="font-medium text-foreground">建议补测指标：</span>
                    <span className="text-muted-foreground">
                      {(summary.missing_metrics ?? []).join("；")}
                    </span>
                  </div>
                )}
                {(summary.jd_gaps?.length ?? 0) > 0 && (
                  <div>
                    <span className="font-medium text-foreground">JD 缺口提醒：</span>
                    <span className="text-muted-foreground">
                      {(summary.jd_gaps ?? []).join("；")}
                    </span>
                  </div>
                )}
              </div>
            )}

            <VisibleProjectEditor
              docKey={`project:${projectId}:resume:${activeSelection.id}`}
              value={draft.content_md}
              onChange={(content_md) => patchVariant({ content_md })}
              placeholder="编辑当前岗位版本的简历项目描述…"
              compact
            />
          </div>
        )
      )}

      {(applicationsQuery.data?.length ?? 0) > 0 && (
        <div className="flex flex-col gap-1.5 rounded-lg border bg-muted/15 p-3 text-xs">
          <p className="flex items-center gap-1.5 font-medium text-foreground">
            <BriefcaseBusiness className="size-3.5 text-muted-foreground" />
            关联求职投递
            <span className="tabular-nums text-muted-foreground">
              {applicationsQuery.data?.length ?? 0}
            </span>
          </p>
          <ul className="divide-y rounded-md border bg-background">
            {(applicationsQuery.data ?? []).map((app) => (
              <li key={app.application_id}>
                <button
                  type="button"
                  onClick={() => navigate(`/career?app=${app.application_id}`)}
                  className="flex w-full items-center justify-between gap-2 px-2.5 py-1.5 text-left hover:bg-muted/50"
                >
                  <div className="flex min-w-0 items-center gap-2">
                    <span className="truncate font-medium text-foreground">{app.company}</span>
                    <span className="truncate text-muted-foreground">{app.role_title}</span>
                    {app.variant_label && (
                      <Badge variant="secondary" className="shrink-0 text-[10px] font-normal">
                        {app.variant_label}
                      </Badge>
                    )}
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <Badge
                      variant="outline"
                      className={cn("text-[10px] font-normal", JOB_STATUS_BADGE_CLASSES[app.status])}
                    >
                      {JOB_STATUS_LABELS[app.status]}
                    </Badge>
                    <ArrowUpRight className="size-3 text-muted-foreground" />
                  </div>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}

      <ResumeJdDialog
        open={jdOpen}
        onOpenChange={setJdOpen}
        projectId={projectId}
        projectName={projectName}
        hasLocalRepo={hasLocalRepo}
        onBeforeRun={async () => {
          await autoSave.flushNow();
          if (onBeforeGenerate) {
            await onBeforeGenerate();
          }
        }}
        onSaved={handleVariantSavedFromDialog}
      />

      <ConfirmDialog
        open={deleteTarget !== null}
        onOpenChange={(next) => {
          if (!next) {
            setDeleteTarget(null);
          }
        }}
        title="删除简历版本"
        description={
          deleteTarget
            ? `确认删除「${deleteTarget.label}」？${
                deleteTarget.is_active
                  ? "若存在其他备选版本，将自动提升最新一条为默认主版本。"
                  : ""
              }`
            : ""
        }
        confirmLabel="确认删除"
        destructive
        pending={deleteVariant.isPending}
        onConfirm={handleConfirmDelete}
      />
    </section>
  );
}
