import { useCallback, useEffect, useRef, useState } from "react";
import { AutoHeight } from "@animate-ui/react/primitives/effects/auto-height";
import { useNavigate } from "react-router-dom";
import { openUrl } from "@tauri-apps/plugin-opener";
import { BookOpen, ChevronDown, ChevronRight, ExternalLink, Sparkles, Star, Trash2 } from "lucide-react";
import type { Pitfall, PitfallSeverity, PitfallStatus } from "@/bindings";
import { MarkdownEditor } from "@/components/editor/markdown-editor";
import { SaveIndicator } from "@/components/save-indicator";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { PitfallAiButton } from "@/features/ai/ai-assist-triggers";
import { useKbFolders } from "@/features/kb/api";
import {
  useDerivedNotesFromPitfall,
  useExtractNoteFromPitfall,
} from "@/features/links/api";
import { useProjects } from "@/features/projects/api";
import { useSkills } from "@/features/skills/api";
import { useAutoSave } from "@/hooks/use-auto-save";
import { toIpcError } from "@/lib/ipc";
import { useDirtyStore } from "@/stores/dirty";
import {
  formatShortDate,
  PITFALL_SEVERITY_LABELS,
  PITFALL_STATUS_LABELS,
  SELECT_CLASS,
} from "@/lib/labels";
import { useDeletePitfall, useExtractStarFromPitfall, usePitfallDetail, useUpdatePitfall } from "./api";

interface PitfallDraft {
  title: string;
  project_id: string;
  status: PitfallStatus;
  severity: PitfallSeverity;
  symptom_md: string;
  investigation_md: string;
  root_cause_md: string;
  solution_md: string;
  verification_md: string;
  is_interview_focus: boolean;
  reference_url: string;
  skill_ids: string[];
}

function toDraft(p: Pitfall): PitfallDraft {
  return {
    title: p.title,
    project_id: p.project_id ?? "",
    status: p.status,
    severity: p.severity,
    symptom_md: p.symptom_md,
    investigation_md: p.investigation_md,
    root_cause_md: p.root_cause_md,
    solution_md: p.solution_md,
    verification_md: p.verification_md,
    is_interview_focus: p.is_interview_focus,
    reference_url: p.reference_url ?? "",
    skill_ids: p.skills.map((s) => s.skill_id),
  };
}

interface PitfallDrawerProps {
  pitfallId: string | null;
  onOpenChange: (open: boolean) => void;
  showProjectLink?: boolean;
}

/**
 * 渐进式踩坑编辑抽屉：
 * - `open` 状态下空的根因/解法默认轻折叠，避免录入压力；
 * - 500ms 防抖 + 切换/卸载/关窗三层防丢自动保存；
 * - 支持一键提炼为 STAR 收获草稿（无项目归属时弹窗选择目标项目）。
 */
export function PitfallDrawer({
  pitfallId,
  onOpenChange,
  showProjectLink = false,
}: PitfallDrawerProps) {
  const navigate = useNavigate();
  const detail = usePitfallDetail(pitfallId ?? "");
  const pitfall = detail.data ?? null;
  const skills = useSkills();
  const projects = useProjects();
  const kbFolders = useKbFolders();
  const derivedNotes = useDerivedNotesFromPitfall(pitfallId ?? "");
  const extractNote = useExtractNoteFromPitfall();
  const updatePitfall = useUpdatePitfall();
  const deletePitfall = useDeletePitfall();
  const extractStar = useExtractStarFromPitfall();

  const [draft, setDraft] = useState<PitfallDraft | null>(null);
  const [showInvestigation, setShowInvestigation] = useState(true);
  const [showRootCause, setShowRootCause] = useState(true);
  const [showSolution, setShowSolution] = useState(true);
  const [showVerification, setShowVerification] = useState(true);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [starDialogOpen, setStarDialogOpen] = useState(false);
  const [starTargetProject, setStarTargetProject] = useState("");
  const [noteDialogOpen, setNoteDialogOpen] = useState(false);
  const [noteTargetFolder, setNoteTargetFolder] = useState("");
  const [noteCustomTitle, setNoteCustomTitle] = useState("");
  const [actionError, setActionError] = useState<string | null>(null);
  const [extractingStar, setExtractingStar] = useState(false);

  const onSave = useCallback(
    async (entityId: string, payload: PitfallDraft) => {
      await updatePitfall.mutateAsync({
        id: entityId,
        input: {
          title: payload.title,
          project_id: payload.project_id,
          status: payload.status,
          severity: payload.severity,
          symptom_md: payload.symptom_md,
          investigation_md: payload.investigation_md,
          root_cause_md: payload.root_cause_md,
          solution_md: payload.solution_md,
          verification_md: payload.verification_md,
          is_interview_focus: payload.is_interview_focus,
          reference_url: payload.reference_url,
          skill_ids: payload.skill_ids,
        },
      });
    },
    [updatePitfall],
  );

  const autoSave = useAutoSave<PitfallDraft>({
    dirtyKey: pitfall ? `pitfall:${pitfall.id}` : "pitfall:none",
    onSave,
  });

  const hydratedIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (!pitfall) {
      hydratedIdRef.current = null;
      setDraft(null);
      return;
    }
    if (hydratedIdRef.current !== pitfall.id) {
      hydratedIdRef.current = pitfall.id;
      const next = toDraft(pitfall);
      setDraft(next);
      setShowInvestigation(next.status !== "open" || next.investigation_md.trim() !== "");
      setShowRootCause(next.status !== "open" || next.root_cause_md.trim() !== "");
      setShowSolution(next.status !== "open" || next.solution_md.trim() !== "");
      setShowVerification(next.status === "solved" || next.verification_md.trim() !== "");
      setStarTargetProject(next.project_id);
      setActionError(null);
    }
  }, [pitfall]);

  const patch = (partial: Partial<PitfallDraft>) => {
    if (!pitfall || !draft) {
      return;
    }
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(pitfall.id, next, pitfall.project_id ?? null, next.project_id || null);
  };

  const toggleSkill = (skillId: string) => {
    if (!draft) {
      return;
    }
    const has = draft.skill_ids.includes(skillId);
    const skill_ids = has
      ? draft.skill_ids.filter((id) => id !== skillId)
      : [...draft.skill_ids, skillId];
    patch({ skill_ids });
  };

  const handleExtractStar = async (targetProjectId: string | null) => {
    if (!pitfall || extractingStar || extractStar.isPending) {
      return;
    }
    try {
      setExtractingStar(true);
      setActionError(null);
      await autoSave.flushNow();
      const projectId = targetProjectId ?? pitfall.project_id;
      if (projectId) {
        await useDirtyStore.getState().pending[`project:${projectId}`]?.flush();
      }
      const harvest = await extractStar.mutateAsync({
        pitfallId: pitfall.id,
        targetProjectId,
      });
      setStarDialogOpen(false);
      onOpenChange(false);
      navigate(`/projects/${harvest.project_id}?tab=harvests&drawer=${harvest.id}`);
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    } finally {
      setExtractingStar(false);
    }
  };

  const handleExtractNote = async () => {
    if (!pitfall) {
      return;
    }
    try {
      setActionError(null);
      await autoSave.flushNow();
      const created = await extractNote.mutateAsync({
        pitfallId: pitfall.id,
        targetFolderId: noteTargetFolder || null,
        customTitle: noteCustomTitle.trim() || null,
      });
      setNoteDialogOpen(false);
      onOpenChange(false);
      const returnPath = pitfall.project_id
        ? `/projects/${pitfall.project_id}?tab=pitfalls&drawer=${pitfall.id}`
        : `/pitfalls?drawer=${pitfall.id}`;
      navigate(`/kb?note=${created.id}&from=${encodeURIComponent(returnPath)}`);
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleDelete = async () => {
    if (!pitfall) {
      return;
    }
    try {
      await deletePitfall.mutateAsync(pitfall.id);
      autoSave.cancel();
      setConfirmDelete(false);
      onOpenChange(false);
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  return (
    <>
      <Sheet open={pitfallId !== null} onOpenChange={onOpenChange}>
        <SheetContent className="max-w-2xl">
          {pitfall && draft && hydratedIdRef.current === pitfall.id ? (
            <>
              <SheetHeader>
                <div className="flex items-center justify-between gap-2">
                  <SheetTitle className="flex-1">
                    <Input
                      value={draft.title}
                      onChange={(e) => patch({ title: e.target.value })}
                      className="h-8 border-transparent px-1 text-base font-semibold shadow-none hover:border-input focus-visible:border-ring"
                      aria-label="踩坑标题"
                    />
                  </SheetTitle>
                  <SaveIndicator state={autoSave.saveState} error={autoSave.saveError} />
                </div>
                <SheetDescription className="flex flex-wrap items-center gap-2 pl-1">
                  <Button
                    type="button"
                    variant={draft.is_interview_focus ? "secondary" : "outline"}
                    size="xs"
                    onClick={() => patch({ is_interview_focus: !draft.is_interview_focus })}
                  >
                    <Star
                      className={`size-3 ${draft.is_interview_focus ? "fill-amber-400 text-amber-500" : ""}`}
                    />
                    {draft.is_interview_focus ? "已标为面试重点" : "标为面试重点"}
                  </Button>
                  <span>创建于 {formatShortDate(pitfall.created_at)}</span>
                  {pitfall.resolved_at && <span>· 解决于 {formatShortDate(pitfall.resolved_at)}</span>}
                  {showProjectLink && pitfall.project_id && (
                    <button
                      type="button"
                      onClick={() => {
                        onOpenChange(false);
                        navigate(`/projects/${pitfall.project_id}?tab=pitfalls&drawer=${pitfall.id}`);
                      }}
                      className="text-primary hover:underline"
                    >
                      跳回项目：{pitfall.project_name ?? pitfall.project_id}
                    </button>
                  )}
                </SheetDescription>
              </SheetHeader>

              <div className="flex flex-1 flex-col gap-4 overflow-y-auto p-5">
                <div className="grid grid-cols-3 gap-2">
                  <div className="flex flex-col gap-1">
                    <Label>解决状态</Label>
                    <select
                      className={SELECT_CLASS}
                      value={draft.status}
                      onChange={(e) => {
                        const status = e.target.value as PitfallStatus;
                        if (status !== "open") {
                          setShowRootCause(true);
                          setShowSolution(true);
                        }
                        patch({ status });
                      }}
                    >
                      {(Object.keys(PITFALL_STATUS_LABELS) as PitfallStatus[]).map((s) => (
                        <option key={s} value={s}>
                          {PITFALL_STATUS_LABELS[s]}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label>严重度</Label>
                    <select
                      className={SELECT_CLASS}
                      value={draft.severity}
                      onChange={(e) => patch({ severity: e.target.value as PitfallSeverity })}
                    >
                      {(Object.keys(PITFALL_SEVERITY_LABELS) as PitfallSeverity[]).map((s) => (
                        <option key={s} value={s}>
                          {PITFALL_SEVERITY_LABELS[s]}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label>所属项目</Label>
                    <select
                      className={SELECT_CLASS}
                      value={draft.project_id}
                      onChange={(e) => patch({ project_id: e.target.value })}
                    >
                      <option value="">无归属（独立排错）</option>
                      {projects.data?.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.name}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                <div className="flex flex-col gap-1.5">
                  <Label>关联技术栈</Label>
                  <div className="flex flex-wrap gap-1.5">
                    {skills.data?.map((item) => {
                      const active = draft.skill_ids.includes(item.skill.id);
                      return (
                        <button
                          key={item.skill.id}
                          type="button"
                          onClick={() => toggleSkill(item.skill.id)}
                          className={`rounded-full border px-2.5 py-0.5 text-xs transition-colors ${
                            active
                              ? "border-primary bg-primary text-primary-foreground"
                              : "bg-background text-muted-foreground hover:text-foreground"
                          }`}
                        >
                          {item.skill.name}
                        </button>
                      );
                    })}
                    {(skills.data?.length ?? 0) === 0 && (
                      <span className="text-xs text-muted-foreground">暂无技术栈，可先在「技术栈词典」添加</span>
                    )}
                  </div>
                </div>

                <div className="flex flex-col gap-1">
                  <Label htmlFor="pitfall-ref-url">参考链接 / 代码锚点（Commit / PR / Issue）</Label>
                  <div className="flex gap-1.5">
                    <Input
                      id="pitfall-ref-url"
                      value={draft.reference_url}
                      onChange={(e) => patch({ reference_url: e.target.value })}
                      placeholder="https://github.com/..."
                      className="h-8 text-xs"
                    />
                    {draft.reference_url.startsWith("http") && (
                      <Button
                        type="button"
                        variant="outline"
                        size="icon-sm"
                        title="在浏览器打开"
                        onClick={() => void openUrl(draft.reference_url)}
                      >
                        <ExternalLink className="size-3.5" />
                      </Button>
                    )}
                  </div>
                </div>

                <section className="flex flex-col gap-1.5">
                  <Label>1. 现象与报错（支持直接粘贴截图）</Label>
                  <MarkdownEditor
                    docKey={`pitfall:${pitfall.id}:symptom`}
                    value={draft.symptom_md}
                    onChange={(symptom_md) => patch({ symptom_md })}
                    placeholder="记录报错日志、复现步骤与截图…"
                    compact
                  />
                </section>

                <section className="flex flex-col gap-1.5">
                  <button
                    type="button"
                    onClick={() => setShowInvestigation((v) => !v)}
                    className="flex w-fit items-center gap-1 text-xs font-medium text-muted-foreground hover:text-foreground"
                  >
                    {showInvestigation ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
                    2. 排查过程
                    {!showInvestigation && draft.investigation_md.trim() === "" && (
                      <span className="text-[11px] opacity-70">（记录尝试、观察与判断）</span>
                    )}
                  </button>
                  <AutoHeight deps={[showInvestigation]} transition={{ duration: 0.2, ease: [0.16, 1, 0.3, 1] }}>
                    {showInvestigation && (
                      <MarkdownEditor
                        docKey={`pitfall:${pitfall.id}:investigation`}
                        value={draft.investigation_md}
                        onChange={(investigation_md) => patch({ investigation_md })}
                        placeholder="记录排查步骤、日志线索与排除的假设…"
                        compact
                      />
                    )}
                  </AutoHeight>
                </section>

                <section className="flex flex-col gap-1.5">
                  <button
                    type="button"
                    onClick={() => setShowRootCause((v) => !v)}
                    className="flex w-fit items-center gap-1 text-xs font-medium text-muted-foreground hover:text-foreground"
                  >
                    {showRootCause ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
                    3. 根因分析
                    {!showRootCause && draft.root_cause_md.trim() === "" && (
                      <span className="text-[11px] opacity-70">（open 状态暂空，点击展开补充）</span>
                    )}
                  </button>
                  <AutoHeight deps={[showRootCause]} transition={{ duration: 0.2, ease: [0.16, 1, 0.3, 1] }}>
                    {showRootCause && (
                      <MarkdownEditor
                        docKey={`pitfall:${pitfall.id}:root`}
                        value={draft.root_cause_md}
                        onChange={(root_cause_md) => patch({ root_cause_md })}
                        placeholder="定位到的底层根因…"
                        compact
                      />
                    )}
                  </AutoHeight>
                </section>

                <section className="flex flex-col gap-1.5">
                  <button
                    type="button"
                    onClick={() => setShowSolution((v) => !v)}
                    className="flex w-fit items-center gap-1 text-xs font-medium text-muted-foreground hover:text-foreground"
                  >
                    {showSolution ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
                    4. 解决方案
                    {!showSolution && draft.solution_md.trim() === "" && (
                      <span className="text-[11px] opacity-70">（解决后补充）</span>
                    )}
                  </button>
                  <AutoHeight deps={[showSolution]} transition={{ duration: 0.2, ease: [0.16, 1, 0.3, 1] }}>
                    {showSolution && (
                      <MarkdownEditor
                        docKey={`pitfall:${pitfall.id}:solution`}
                        value={draft.solution_md}
                        onChange={(solution_md) => patch({ solution_md })}
                        placeholder="修复步骤、代码片段或临时绕过方案…"
                        compact
                      />
                    )}
                  </AutoHeight>
                </section>

                <section className="flex flex-col gap-1.5">
                  <button
                    type="button"
                    onClick={() => setShowVerification((v) => !v)}
                    className="flex w-fit items-center gap-1 text-xs font-medium text-muted-foreground hover:text-foreground"
                  >
                    {showVerification ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
                    5. 验证结果
                    {!showVerification && draft.verification_md.trim() === "" && (
                      <span className="text-[11px] opacity-70">（测试命令、输出、截图与适用条件）</span>
                    )}
                  </button>
                  <AutoHeight deps={[showVerification]} transition={{ duration: 0.2, ease: [0.16, 1, 0.3, 1] }}>
                    {showVerification && (
                      <MarkdownEditor
                        docKey={`pitfall:${pitfall.id}:verification`}
                        value={draft.verification_md}
                        onChange={(verification_md) => patch({ verification_md })}
                        placeholder="记录验证命令、通过输出、截图或适用边界…"
                        compact
                      />
                    )}
                  </AutoHeight>
                </section>

                {(derivedNotes.data?.length ?? 0) > 0 && (
                  <section className="flex flex-col gap-1.5 rounded-lg border bg-muted/20 p-3">
                    <span className="text-xs font-medium text-muted-foreground">
                      已整理为知识笔记（保留来源）
                    </span>
                    <div className="flex flex-wrap gap-1.5">
                      {derivedNotes.data?.map((n) => (
                        <button
                          key={n.note_id}
                          type="button"
                          onClick={() => {
                            onOpenChange(false);
                            const returnPath = pitfall.project_id
                              ? `/projects/${pitfall.project_id}?tab=pitfalls&drawer=${pitfall.id}`
                              : `/pitfalls?drawer=${pitfall.id}`;
                            navigate(`/kb?note=${n.note_id}&from=${encodeURIComponent(returnPath)}`);
                          }}
                          className="inline-flex items-center gap-1 rounded-md border bg-background px-2 py-1 text-xs hover:border-primary"
                        >
                          <BookOpen className="size-3 text-muted-foreground" />
                          <span>{n.title}</span>
                          <span className="text-[10px] text-muted-foreground">
                            （{n.folder_path}）
                          </span>
                        </button>
                      ))}
                    </div>
                  </section>
                )}

                {actionError !== null && (
                  <p role="alert" className="text-xs text-destructive">
                    {actionError}
                  </p>
                )}
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 border-t px-5 py-3">
                <Button
                  type="button"
                  variant="destructive"
                  size="sm"
                  onClick={() => setConfirmDelete(true)}
                >
                  <Trash2 className="size-3.5" />
                  删除
                </Button>
                <div className="flex flex-wrap items-center gap-2">
                  <PitfallAiButton
                    pitfallId={pitfall.id}
                    projectId={draft.project_id || null}
                    onBeforeRun={() => autoSave.flushNow()}
                  />
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => {
                      setNoteCustomTitle(draft.title);
                      setNoteTargetFolder("");
                      setNoteDialogOpen(true);
                    }}
                  >
                    <BookOpen className="size-3.5" />
                    整理为笔记
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    disabled={extractingStar || extractStar.isPending}
                    onClick={() => {
                      if (draft.project_id === "") {
                        setStarDialogOpen(true);
                      } else {
                        void handleExtractStar(draft.project_id);
                      }
                    }}
                  >
                    <Sparkles className="size-3.5" />
                    提炼为 STAR 收获
                  </Button>
                </div>
              </div>
            </>
          ) : (
            <SheetHeader>
              <SheetTitle>踩坑详情</SheetTitle>
              <SheetDescription>
                {detail.isError ? toIpcError(detail.error).message : "正在加载记录…"}
              </SheetDescription>
            </SheetHeader>
          )}
        </SheetContent>
      </Sheet>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="删除踩坑记录"
        description="删除后无法恢复，关联的全文索引也会同步清理。确认删除？"
        confirmLabel="删除"
        destructive
        pending={deletePitfall.isPending}
        onConfirm={handleDelete}
      />

      <Dialog open={starDialogOpen} onOpenChange={setStarDialogOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>选择 STAR 收获所属项目</DialogTitle>
          </DialogHeader>
          <p className="text-xs text-muted-foreground">
            这条踩坑记录目前未归属项目，请先选择一个目标项目以存放生成的 STAR 草稿。
          </p>
          <select
            className={SELECT_CLASS}
            value={starTargetProject}
            onChange={(e) => setStarTargetProject(e.target.value)}
          >
            <option value="">请选择项目…</option>
            {projects.data?.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
          <DialogFooter>
            <Button variant="outline" onClick={() => setStarDialogOpen(false)}>
              取消
            </Button>
            <Button
              disabled={starTargetProject === "" || extractingStar || extractStar.isPending}
              onClick={() => void handleExtractStar(starTargetProject)}
            >
              生成并跳转
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={noteDialogOpen} onOpenChange={setNoteDialogOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>从踩坑整理为独立笔记</DialogTitle>
          </DialogHeader>
          <p className="text-xs text-muted-foreground">
            将在同一事务内复制现象、排查、根因、解法、验证、图片引用与技术标签到新笔记，保留来源关系；之后两边可独立编辑。
          </p>
          <div className="flex flex-col gap-2">
            <div className="flex flex-col gap-1">
              <Label>笔记标题</Label>
              <Input
                value={noteCustomTitle}
                onChange={(e) => setNoteCustomTitle(e.target.value)}
                placeholder="输入笔记标题…"
                className="h-8 text-xs"
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label>存放目录</Label>
              <select
                className={SELECT_CLASS}
                value={noteTargetFolder}
                onChange={(e) => setNoteTargetFolder(e.target.value)}
              >
                <option value="">根目录</option>
                {kbFolders.data?.map((folder) => (
                  <option key={folder.id} value={folder.id}>
                    {folder.name}
                  </option>
                ))}
              </select>
            </div>
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setNoteDialogOpen(false)}>
              取消
            </Button>
            <Button
              disabled={noteCustomTitle.trim() === "" || extractNote.isPending}
              onClick={() => void handleExtractNote()}
            >
              创建并打开笔记
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
