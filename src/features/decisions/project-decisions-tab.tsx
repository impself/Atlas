import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { useNavigate } from "react-router-dom";
import { ArrowRight, Plus, Sparkles, Trash2 } from "lucide-react";
import type { Decision, DecisionStatus } from "@/bindings";
import { MarkdownEditor } from "@/components/editor/markdown-editor";
import { SaveIndicator } from "@/components/save-indicator";
import { LinkedNotesPanel } from "@/features/links/linked-notes-panel";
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
import { useAutoSave } from "@/hooks/use-auto-save";
import { toIpcError } from "@/lib/ipc";
import { DECISION_STATUS_LABELS, SELECT_CLASS } from "@/lib/labels";
import {
  useCreateDecision,
  useDecisions,
  useDeleteDecision,
  useExtractStarFromDecision,
  useUpdateDecision,
} from "./api";

interface DecisionDraft {
  title: string;
  status: DecisionStatus;
  decided_on: string;
  context_md: string;
  alternatives_md: string;
  choice_md: string;
  rationale_md: string;
  superseded_by_id: string;
}

function toDraft(d: Decision): DecisionDraft {
  return {
    title: d.title,
    status: d.status,
    decided_on: d.decided_on,
    context_md: d.context_md,
    alternatives_md: d.alternatives_md,
    choice_md: d.choice_md,
    rationale_md: d.rationale_md,
    superseded_by_id: d.superseded_by_id ?? "",
  };
}

interface ProjectDecisionsTabProps {
  projectId: string;
  initialDrawerId?: string | null;
}

export function ProjectDecisionsTab({ projectId, initialDrawerId }: ProjectDecisionsTabProps) {
  const navigate = useNavigate();
  const decisions = useDecisions(projectId);
  const createDecision = useCreateDecision();
  const updateDecision = useUpdateDecision();
  const deleteDecision = useDeleteDecision();
  const extractStar = useExtractStarFromDecision();

  const [quickTitle, setQuickTitle] = useState("");
  const [activeId, setActiveId] = useState<string | null>(initialDrawerId ?? null);
  const [draft, setDraft] = useState<DecisionDraft | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [extractingStar, setExtractingStar] = useState(false);

  useEffect(() => {
    if (initialDrawerId) {
      setActiveId(initialDrawerId);
    }
  }, [initialDrawerId]);

  const activeDecision = decisions.data?.find((d) => d.id === activeId) ?? null;

  const onSave = useCallback(
    async (entityId: string, payload: DecisionDraft) => {
      await updateDecision.mutateAsync({
        id: entityId,
        input: {
          title: payload.title,
          status: payload.status,
          decided_on: payload.decided_on,
          context_md: payload.context_md,
          alternatives_md: payload.alternatives_md,
          choice_md: payload.choice_md,
          rationale_md: payload.rationale_md,
          superseded_by_id: payload.superseded_by_id,
        },
      });
    },
    [updateDecision],
  );

  const autoSave = useAutoSave<DecisionDraft>({
    dirtyKey: activeDecision ? `decision:${activeDecision.id}` : "decision:none",
    onSave,
  });

  const hydratedIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (!activeDecision) {
      hydratedIdRef.current = null;
      setDraft(null);
      return;
    }
    if (hydratedIdRef.current !== activeDecision.id) {
      hydratedIdRef.current = activeDecision.id;
      setDraft(toDraft(activeDecision));
      setError(null);
    }
  }, [activeDecision]);

  const patch = (partial: Partial<DecisionDraft>) => {
    if (!activeDecision || !draft) {
      return;
    }
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(activeDecision.id, next, projectId);
  };

  const submitQuick = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = quickTitle.trim();
    if (trimmed === "" || createDecision.isPending) {
      return;
    }
    try {
      setError(null);
      const created = await createDecision.mutateAsync({
        project_id: projectId,
        title: trimmed,
      });
      setQuickTitle("");
      setActiveId(created.id);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleExtractStar = async () => {
    if (!activeDecision || extractingStar || extractStar.isPending) {
      return;
    }
    try {
      setExtractingStar(true);
      setError(null);
      await autoSave.flushNow();
      const harvest = await extractStar.mutateAsync(activeDecision.id);
      setActiveId(null);
      navigate(`/projects/${projectId}?tab=harvests&drawer=${harvest.id}`);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    } finally {
      setExtractingStar(false);
    }
  };

  const handleDelete = async () => {
    if (!activeDecision) {
      return;
    }
    try {
      await deleteDecision.mutateAsync(activeDecision.id);
      autoSave.cancel();
      setConfirmDelete(false);
      setActiveId(null);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const titleById = new Map((decisions.data ?? []).map((d) => [d.id, d.title]));

  return (
    <div className="flex flex-col gap-3">
      <form onSubmit={submitQuick} className="flex max-w-xl gap-2">
        <Input
          data-quick-create
          value={quickTitle}
          onChange={(e) => setQuickTitle(e.target.value)}
          placeholder="记录一条架构决策（MADR）标题，回车新建…"
          aria-label="新决策标题"
        />
        <Button type="submit" size="sm" disabled={quickTitle.trim() === "" || createDecision.isPending}>
          <Plus className="size-4" />
          新建
        </Button>
      </form>

      {error !== null && <p className="text-xs text-destructive">{error}</p>}
      {decisions.data?.length === 0 && (
        <div className="rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">
          暂无架构决策记录。记下关键取舍与备选方案，避免半年后忘记当时为何这样拍板。
        </div>
      )}

      <ul className="flex flex-col gap-2.5">
        {decisions.data?.map((item) => {
          const supersededTitle = item.superseded_by_id ? titleById.get(item.superseded_by_id) : null;
          return (
            <li
              key={item.id}
              className="flex flex-col gap-1.5 rounded-lg border bg-card p-4 transition-colors hover:border-foreground/25"
            >
              <div className="flex items-start justify-between gap-2">
                <button
                  type="button"
                  onClick={() => setActiveId(item.id)}
                  className="text-left text-sm font-medium hover:underline"
                >
                  {item.title}
                </button>
                <div className="flex shrink-0 items-center gap-2">
                  <span className="text-xs text-muted-foreground">{item.decided_on}</span>
                  <Badge variant={item.status === "accepted" ? "default" : "secondary"}>
                    {DECISION_STATUS_LABELS[item.status]}
                  </Badge>
                </div>
              </div>
              {item.choice_md.trim() !== "" && (
                <p className="line-clamp-2 text-xs text-muted-foreground">{item.choice_md}</p>
              )}
              {item.superseded_by_id && (
                <button
                  type="button"
                  onClick={() => setActiveId(item.superseded_by_id ?? null)}
                  className="inline-flex w-fit items-center gap-1 text-xs text-primary hover:underline"
                >
                  <ArrowRight className="size-3" />
                  已被替代：{supersededTitle ?? item.superseded_by_id}
                </button>
              )}
            </li>
          );
        })}
      </ul>

      <Sheet
        open={activeDecision !== null}
        onOpenChange={(open) => {
          if (!open) {
            setActiveId(null);
          }
        }}
      >
        <SheetContent className="max-w-2xl">
          {activeDecision && draft && hydratedIdRef.current === activeDecision.id && (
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
                <SheetDescription className="pl-1">轻量 MADR 四段式架构决策</SheetDescription>
              </SheetHeader>

              <div className="flex flex-1 flex-col gap-4 overflow-y-auto p-5">
                <div className="grid grid-cols-3 gap-2">
                  <div className="flex flex-col gap-1">
                    <Label>状态</Label>
                    <select
                      className={SELECT_CLASS}
                      value={draft.status}
                      onChange={(e) => patch({ status: e.target.value as DecisionStatus })}
                    >
                      {(Object.keys(DECISION_STATUS_LABELS) as DecisionStatus[]).map((s) => (
                        <option key={s} value={s}>
                          {DECISION_STATUS_LABELS[s]}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label>决策日期</Label>
                    <Input
                      type="date"
                      className="h-8 text-xs"
                      value={draft.decided_on}
                      onChange={(e) => patch({ decided_on: e.target.value })}
                    />
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label>被谁替代</Label>
                    <select
                      className={SELECT_CLASS}
                      value={draft.superseded_by_id}
                      onChange={(e) =>
                        patch({
                          superseded_by_id: e.target.value,
                          status: e.target.value !== "" ? "superseded" : draft.status,
                        })
                      }
                    >
                      <option value="">无</option>
                      {decisions.data
                        ?.filter((d) => d.id !== activeDecision.id)
                        .map((d) => (
                          <option key={d.id} value={d.id}>
                            {d.title}
                          </option>
                        ))}
                    </select>
                  </div>
                </div>

                <section className="flex flex-col gap-1.5">
                  <Label>1. 面临抉择与约束</Label>
                  <MarkdownEditor
                    docKey={`decision:${activeDecision.id}:context`}
                    value={draft.context_md}
                    onChange={(context_md) => patch({ context_md })}
                    placeholder="业务/工程背景与硬性约束…"
                    compact
                  />
                </section>
                <section className="flex flex-col gap-1.5">
                  <Label>2. 考虑过的备选方案</Label>
                  <MarkdownEditor
                    docKey={`decision:${activeDecision.id}:alternatives`}
                    value={draft.alternatives_md}
                    onChange={(alternatives_md) => patch({ alternatives_md })}
                    placeholder="当时对比过的方案列表…"
                    compact
                  />
                </section>
                <section className="flex flex-col gap-1.5">
                  <Label>3. 最终选择</Label>
                  <MarkdownEditor
                    docKey={`decision:${activeDecision.id}:choice`}
                    value={draft.choice_md}
                    onChange={(choice_md) => patch({ choice_md })}
                    placeholder="最终拍板采纳的方案…"
                    compact
                  />
                </section>
                <section className="flex flex-col gap-1.5">
                  <Label>4. 权衡理由与代价</Label>
                  <MarkdownEditor
                    docKey={`decision:${activeDecision.id}:rationale`}
                    value={draft.rationale_md}
                    onChange={(rationale_md) => patch({ rationale_md })}
                    placeholder="决定性理由与接受的负面代价（Trade-offs）…"
                    compact
                  />
                </section>

                <LinkedNotesPanel
                  sourceType="decision"
                  sourceId={activeDecision.id}
                  returnPath={`/projects/${projectId}?tab=decisions&drawer=${activeDecision.id}`}
                />
              </div>

              <div className="flex items-center justify-between border-t px-5 py-3">
                <Button variant="destructive" size="sm" onClick={() => setConfirmDelete(true)}>
                  <Trash2 className="size-3.5" />
                  删除
                </Button>
                <Button
                  size="sm"
                  disabled={extractingStar || extractStar.isPending}
                  onClick={() => void handleExtractStar()}
                >
                  <Sparkles className="size-3.5" />
                  提炼为 STAR 收获
                </Button>
              </div>
            </>
          )}
        </SheetContent>
      </Sheet>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="删除架构决策"
        description="删除后无法恢复。若被旧决策引用为替代者，旧决策会被保留且替代链接自动置空。"
        confirmLabel="删除"
        destructive
        pending={deleteDecision.isPending}
        onConfirm={handleDelete}
      />
    </div>
  );
}
