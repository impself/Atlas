import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Plus, Trash2 } from "lucide-react";
import type { Harvest, HarvestKind } from "@/bindings";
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
  };
}

interface ProjectHarvestsTabProps {
  projectId: string;
  initialDrawerId?: string | null;
}

export function ProjectHarvestsTab({ projectId, initialDrawerId }: ProjectHarvestsTabProps) {
  const [kindFilter, setKindFilter] = useState<HarvestKind | "">("");
  const [newKind, setNewKind] = useState<HarvestKind>("star");
  const [quickTitle, setQuickTitle] = useState("");
  const [activeId, setActiveId] = useState<string | null>(initialDrawerId ?? null);
  const [draft, setDraft] = useState<HarvestDraft | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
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
    autoSave.schedule(activeHarvest.id, next);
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

  const handleDelete = async () => {
    if (!activeHarvest) {
      return;
    }
    try {
      await deleteHarvest.mutateAsync(activeHarvest.id);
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
            aria-label="新收获类型"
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
            value={quickTitle}
            onChange={(e) => setQuickTitle(e.target.value)}
            placeholder="记录亮点 / 里程碑 / 复盘标题…"
            aria-label="新收获标题"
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
          暂无收获记录。也可以在踩坑或 ADR 抽屉里点击「提炼为 STAR 收获」自动生成草稿。
        </div>
      )}

      <ul className="grid grid-cols-1 gap-2.5 lg:grid-cols-2">
        {harvests.data?.map((item) => (
          <li key={item.id} className="flex flex-col gap-2 rounded-lg border bg-card p-4">
            <div className="flex items-start justify-between gap-2">
              <button
                type="button"
                onClick={() => setActiveId(item.id)}
                className="text-left text-sm font-medium hover:underline"
              >
                {item.title}
              </button>
              <Badge variant={item.kind === "star" ? "default" : "secondary"}>
                {HARVEST_KIND_LABELS[item.kind]}
              </Badge>
            </div>
            {item.kind === "star" ? (
              <p className="line-clamp-2 text-xs text-muted-foreground">
                {item.star_result_md.trim() !== ""
                  ? `R: ${item.star_result_md}`
                  : item.star_action_md.trim() !== ""
                    ? `A: ${item.star_action_md}`
                    : item.star_situation_md.trim() || "点击补充 S/T/A/R 细节"}
              </p>
            ) : (
              <p className="line-clamp-2 text-xs text-muted-foreground">
                {item.content_md.trim() || "点击补充正文"}
              </p>
            )}
            <span className="text-[11px] text-muted-foreground">
              更新于 {formatShortDate(item.updated_at)}
            </span>
          </li>
        ))}
      </ul>

      <Sheet
        open={activeHarvest !== null && draft !== null}
        onOpenChange={(open) => {
          if (!open) {
            setActiveId(null);
          }
        }}
      >
        <SheetContent className="max-w-2xl">
          {activeHarvest && draft && (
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
                <SheetDescription className="flex items-center gap-2 pl-1">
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
                </SheetDescription>
              </SheetHeader>

              <div className="flex flex-1 flex-col gap-3 overflow-y-auto p-5">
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
                      <Label>R - Result（量化结果与影响）</Label>
                      <MarkdownEditor
                        docKey={`harvest:${activeHarvest.id}:r`}
                        value={draft.star_result_md}
                        onChange={(star_result_md) => patch({ star_result_md })}
                        placeholder="用数字表达收益，如耗时从 800ms 降至 18ms…"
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
              </div>

              <div className="flex items-center justify-between border-t px-5 py-3">
                <Button variant="destructive" size="sm" onClick={() => setConfirmDelete(true)}>
                  <Trash2 className="size-3.5" />
                  删除
                </Button>
                <span className="text-xs text-muted-foreground">可直接用于简历 STAR 导出</span>
              </div>
            </>
          )}
        </SheetContent>
      </Sheet>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="删除收获记录"
        description="删除后无法恢复，确认删除这条收获卡片吗？"
        confirmLabel="删除"
        destructive
        pending={deleteHarvest.isPending}
        onConfirm={handleDelete}
      />
    </div>
  );
}
