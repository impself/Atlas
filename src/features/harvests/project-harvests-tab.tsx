import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { useNavigate } from "react-router-dom";
import { ArrowUpRight, Check, Copy, Plus, Star, Trash2 } from "lucide-react";
import type { Harvest, HarvestKind } from "@/bindings";
import { HarvestAiButton } from "@/features/ai/ai-assist-triggers";
import { MarkdownEditor } from "@/components/editor/markdown-editor";
import { SaveIndicator } from "@/components/save-indicator";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { Textarea } from "@/components/ui/textarea";
import { useAutoSave } from "@/hooks/use-auto-save";
import { toIpcError } from "@/lib/ipc";
import { formatShortDate, HARVEST_KIND_LABELS, SELECT_CLASS } from "@/lib/labels";
import {
  useCreateHarvest,
  useDeleteHarvest,
  useHarvests,
  useUpdateHarvest,
} from "./api";

interface HarvestDraft {
  kind: HarvestKind;
  title: string;
  content_md: string;
  star_situation_md: string;
  star_task_md: string;
  star_action_md: string;
  star_result_md: string;
  evidence_md: string;
  resume_line: string;
  is_interview_focus: boolean;
}

function toDraft(h: Harvest): HarvestDraft {
  return {
    kind: h.kind,
    title: h.title,
    content_md: h.content_md,
    star_situation_md: h.star_situation_md,
    star_task_md: h.star_task_md,
    star_action_md: h.star_action_md,
    star_result_md: h.star_result_md,
    evidence_md: h.evidence_md,
    resume_line: h.resume_line,
    is_interview_focus: h.is_interview_focus,
  };
}

interface ProjectHarvestsTabProps {
  projectId: string;
  initialDrawerId?: string | null;
}

/** 第四个页签「项目亮点」：支持 STAR / 里程碑 / 复盘、证明材料、单条简历描述复制、重点标记与来源回跳。 */
export function ProjectHarvestsTab({ projectId, initialDrawerId }: ProjectHarvestsTabProps) {
  const navigate = useNavigate();
  const [kindFilter, setKindFilter] = useState<HarvestKind | "">("");
  const [newKind, setNewKind] = useState<HarvestKind>("star");
  const [quickTitle, setQuickTitle] = useState("");
  const [activeId, setActiveId] = useState<string | null>(initialDrawerId ?? null);
  const [draft, setDraft] = useState<HarvestDraft | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (initialDrawerId) {
      setActiveId(initialDrawerId);
    }
  }, [initialDrawerId]);

  const harvests = useHarvests(projectId, kindFilter === "" ? undefined : kindFilter);
  const createHarvest = useCreateHarvest();
  const updateHarvest = useUpdateHarvest();
  const deleteHarvest = useDeleteHarvest();

  const activeHarvest = harvests.data?.find((h) => h.id === activeId) ?? null;

  const onSave = useCallback(
    async (entityId: string, payload: HarvestDraft) => {
      await updateHarvest.mutateAsync({
        id: entityId,
        input: payload,
      });
    },
    [updateHarvest],
  );

  const autoSave = useAutoSave<HarvestDraft>({
    dirtyKey: activeHarvest ? `harvest:${activeHarvest.id}` : "harvest:none",
    onSave,
  });

  const hydratedIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (!activeHarvest) {
      hydratedIdRef.current = null;
      setDraft(null);
      return;
    }
    if (hydratedIdRef.current !== activeHarvest.id) {
      hydratedIdRef.current = activeHarvest.id;
      setDraft(toDraft(activeHarvest));
      setError(null);
    }
  }, [activeHarvest]);

  const patch = (partial: Partial<HarvestDraft>) => {
    if (!activeHarvest || !draft) {
      return;
    }
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(activeHarvest.id, next, projectId);
  };

  const submitQuick = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = quickTitle.trim();
    if (trimmed === "" || createHarvest.isPending) {
      return;
    }
    try {
      setError(null);
      const created = await createHarvest.mutateAsync({
        project_id: projectId,
        kind: newKind,
        title: trimmed,
      });
      setQuickTitle("");
      setActiveId(created.id);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const copyResumeLine = async (id: string, text: string) => {
    if (text.trim() === "") {
      return;
    }
    try {
      await navigator.clipboard.writeText(text.trim());
      setCopiedId(id);
      window.setTimeout(() => setCopiedId((prev) => (prev === id ? null : prev)), 1500);
    } catch {
      setError("复制剪贴板失败，请手动选中复制。");
    }
  };

  const handleDelete = async () => {
    if (!activeHarvest) {
      return;
    }
    try {
      await deleteHarvest.mutateAsync(activeHarvest.id);
      autoSave.cancel();
      setConfirmDelete(false);
      setActiveId(null);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <form onSubmit={submitQuick} className="flex min-w-64 flex-1 max-w-xl gap-2">
          <select
            aria-label="新亮点类型"
            className={SELECT_CLASS}
            value={newKind}
            onChange={(e) => setNewKind(e.target.value as HarvestKind)}
          >
            {(Object.keys(HARVEST_KIND_LABELS) as HarvestKind[]).map((k) => (
              <option key={k} value={k}>
                {HARVEST_KIND_LABELS[k]}
              </option>
            ))}
          </select>
          <Input
            data-quick-create
            value={quickTitle}
            onChange={(e) => setQuickTitle(e.target.value)}
            placeholder="记录项目亮点 / 里程碑 / 复盘标题…"
            aria-label="新亮点标题"
          />
          <Button type="submit" size="sm" disabled={quickTitle.trim() === "" || createHarvest.isPending}>
            <Plus className="size-4" />
            新建
          </Button>
        </form>
        <select
          className={SELECT_CLASS}
          value={kindFilter}
          onChange={(e) => setKindFilter(e.target.value as HarvestKind | "")}
        >
          <option value="">全部类型</option>
          {(Object.keys(HARVEST_KIND_LABELS) as HarvestKind[]).map((k) => (
            <option key={k} value={k}>
              {HARVEST_KIND_LABELS[k]}
            </option>
          ))}
        </select>
      </div>

      {error !== null && <p className="text-xs text-destructive">{error}</p>}
      {harvests.data?.length === 0 && (
        <div className="rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">
          暂无项目亮点。也可以在踩坑记录或架构决策抽屉里点击「提炼为 STAR 收获」自动生成并保留来源。
        </div>
      )}

      <ul className="grid grid-cols-1 gap-2.5 lg:grid-cols-2">
        {harvests.data?.map((item) => (
          <li key={item.id} className="flex flex-col gap-2 rounded-lg border bg-card p-4">
            <div className="flex items-start justify-between gap-2">
              <button
                type="button"
                onClick={() => setActiveId(item.id)}
                className="inline-flex min-w-0 items-center gap-1.5 text-left text-sm font-medium hover:underline"
              >
                {item.is_interview_focus && (
                  <Star className="size-3.5 shrink-0 fill-amber-400 text-amber-500" />
                )}
                <span className="truncate">{item.title}</span>
              </button>
              <Badge variant={item.kind === "star" ? "default" : "secondary"}>
                {HARVEST_KIND_LABELS[item.kind]}
              </Badge>
            </div>
            {item.resume_line.trim() !== "" ? (
              <div className="flex items-start justify-between gap-2 rounded bg-muted/40 px-2.5 py-1.5 text-xs">
                <p className="line-clamp-2 flex-1">{item.resume_line}</p>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  title="复制单条简历描述"
                  aria-label="复制单条简历描述"
                  onClick={() => void copyResumeLine(item.id, item.resume_line)}
                >
                  {copiedId === item.id ? <Check className="size-3" /> : <Copy className="size-3" />}
                </Button>
              </div>
            ) : item.kind === "star" ? (
              <p className="line-clamp-2 text-xs text-muted-foreground">
                {item.star_result_md.trim() !== ""
                  ? `R: ${item.star_result_md}`
                  : item.star_action_md.trim() !== ""
                    ? `A: ${item.star_action_md}`
                    : item.star_situation_md.trim() || "点击补充 S/T/A/R 细节与证明材料"}
              </p>
            ) : (
              <p className="line-clamp-2 text-xs text-muted-foreground">
                {item.content_md.trim() || "点击补充正文"}
              </p>
            )}
            <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted-foreground">
              <span>更新于 {formatShortDate(item.updated_at)}</span>
              {item.sources.length > 0 && (
                <span className="truncate">
                  来源：{item.sources.map((s) => s.title).join(" / ")}
                </span>
              )}
            </div>
          </li>
        ))}
      </ul>

      <Sheet
        open={activeHarvest !== null}
        onOpenChange={(open) => {
          if (!open) {
            setActiveId(null);
          }
        }}
      >
        <SheetContent className="max-w-2xl">
          {activeHarvest && draft && hydratedIdRef.current === activeHarvest.id && (
            <>
              <SheetHeader>
                <div className="flex items-center justify-between gap-2">
                  <SheetTitle className="flex-1">
                    <Input
                      value={draft.title}
                      onChange={(e) => patch({ title: e.target.value })}
                      className="h-8 border-transparent px-1 text-base font-semibold shadow-none hover:border-input focus-visible:border-ring"
                    />
                  </SheetTitle>
                  <SaveIndicator state={autoSave.saveState} error={autoSave.saveError} />
                </div>
                <SheetDescription className="flex flex-wrap items-center gap-2 pl-1">
                  <select
                    className={SELECT_CLASS}
                    value={draft.kind}
                    onChange={(e) => patch({ kind: e.target.value as HarvestKind })}
                  >
                    {(Object.keys(HARVEST_KIND_LABELS) as HarvestKind[]).map((k) => (
                      <option key={k} value={k}>
                        {HARVEST_KIND_LABELS[k]}
                      </option>
                    ))}
                  </select>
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
                </SheetDescription>
              </SheetHeader>

              <div className="flex flex-1 flex-col gap-3 overflow-y-auto p-5">
                {activeHarvest.sources.length > 0 && (
                  <div className="flex flex-wrap items-center gap-2 rounded-md border bg-muted/30 px-3 py-2 text-xs">
                    <span className="text-muted-foreground">提炼来源：</span>
                    {activeHarvest.sources.map((source) => (
                      <button
                        key={`${source.source_type}:${source.source_id}`}
                        type="button"
                        onClick={() => {
                          setActiveId(null);
                          if (source.source_type === "pitfall") {
                            navigate(
                              source.project_id
                                ? `/projects/${source.project_id}?tab=pitfalls&drawer=${source.source_id}`
                                : `/pitfalls?drawer=${source.source_id}`,
                            );
                          } else if (source.project_id) {
                            navigate(
                              `/projects/${source.project_id}?tab=decisions&drawer=${source.source_id}`,
                            );
                          }
                        }}
                        className="inline-flex items-center gap-1 font-medium text-primary hover:underline"
                      >
                        {source.source_type === "pitfall" ? "踩坑" : "决策"}：{source.title}
                        <ArrowUpRight className="size-3" />
                      </button>
                    ))}
                  </div>
                )}

                <section className="flex flex-col gap-1">
                  <div className="flex items-center justify-between">
                    <Label htmlFor="harvest-resume-line">单条简历描述（独立复制，不改写概览整段文案）</Label>
                    <div className="flex items-center gap-1">
                      <HarvestAiButton
                        harvestId={activeHarvest.id}
                        onBeforeRun={() => autoSave.flushNow()}
                        onPickLine={(line) => patch({ resume_line: line })}
                      />
                      <Button
                        type="button"
                        variant="ghost"
                        size="xs"
                        disabled={draft.resume_line.trim() === ""}
                        onClick={() => void copyResumeLine(activeHarvest.id, draft.resume_line)}
                      >
                        {copiedId === activeHarvest.id ? (
                          <Check className="size-3" />
                        ) : (
                          <Copy className="size-3" />
                        )}
                        {copiedId === activeHarvest.id ? "已复制" : "复制"}
                      </Button>
                    </div>
                  </div>
                  <Textarea
                    id="harvest-resume-line"
                    rows={2}
                    value={draft.resume_line}
                    onChange={(e) => patch({ resume_line: e.target.value })}
                    placeholder="用 1–2 句凝练表达个人动作与已验证结果…"
                    className="text-xs"
                  />
                </section>

                {draft.kind === "star" ? (
                  <>
                    <section className="flex flex-col gap-1">
                      <Label>S - Situation（背景与目标）</Label>
                      <MarkdownEditor
                        docKey={`harvest:${activeHarvest.id}:s`}
                        value={draft.star_situation_md}
                        onChange={(star_situation_md) => patch({ star_situation_md })}
                        compact
                      />
                    </section>
                    <section className="flex flex-col gap-1">
                      <Label>T - Task（核心挑战与难点）</Label>
                      <MarkdownEditor
                        docKey={`harvest:${activeHarvest.id}:t`}
                        value={draft.star_task_md}
                        onChange={(star_task_md) => patch({ star_task_md })}
                        compact
                      />
                    </section>
                    <section className="flex flex-col gap-1">
                      <Label>A - Action（关键技术行动）</Label>
                      <MarkdownEditor
                        docKey={`harvest:${activeHarvest.id}:a`}
                        value={draft.star_action_md}
                        onChange={(star_action_md) => patch({ star_action_md })}
                        compact
                      />
                    </section>
                    <section className="flex flex-col gap-1">
                      <Label>R - Result（量化结果与影响，未验证可留空）</Label>
                      <MarkdownEditor
                        docKey={`harvest:${activeHarvest.id}:r`}
                        value={draft.star_result_md}
                        onChange={(star_result_md) => patch({ star_result_md })}
                        placeholder="请基于真实证据填写；未验证前允许留空…"
                        compact
                      />
                    </section>
                  </>
                ) : (
                  <section className="flex flex-col gap-1.5">
                    <Label>正文内容</Label>
                    <MarkdownEditor
                      docKey={`harvest:${activeHarvest.id}:content`}
                      value={draft.content_md}
                      onChange={(content_md) => patch({ content_md })}
                    />
                  </section>
                )}

                <section className="flex flex-col gap-1">
                  <Label>证明材料（测试结果、截图、Commit / PR 链接）</Label>
                  <MarkdownEditor
                    docKey={`harvest:${activeHarvest.id}:evidence`}
                    value={draft.evidence_md}
                    onChange={(evidence_md) => patch({ evidence_md })}
                    placeholder="补充可核验证据，支持直接粘贴截图…"
                    compact
                  />
                </section>
              </div>

              <div className="flex items-center justify-between border-t px-5 py-3">
                <Button variant="destructive" size="sm" onClick={() => setConfirmDelete(true)}>
                  <Trash2 className="size-3.5" />
                  删除
                </Button>
                <span className="text-xs text-muted-foreground">标记重点后会进入面试准备与面试导出</span>
              </div>
            </>
          )}
        </SheetContent>
      </Sheet>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="删除项目亮点"
        description="删除后无法恢复，确认删除这条记录吗？"
        confirmLabel="删除"
        destructive
        pending={deleteHarvest.isPending}
        onConfirm={handleDelete}
      />
    </div>
  );
}
