import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { ArrowRight, CheckCircle2, Play, Plus, RotateCcw, Star, Trash2, X } from "lucide-react";
import type { InterviewQuestion, MasteryStatus } from "@/bindings";
import { MarkdownEditor } from "@/components/editor/markdown-editor";
import { InterviewAiButton } from "@/features/ai/ai-assist-triggers";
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
import { usePitfalls } from "@/features/pitfalls/api";
import { useHarvests } from "@/features/harvests/api";
import { useAutoSave } from "@/hooks/use-auto-save";
import { toIpcError } from "@/lib/ipc";
import { formatShortDate, MASTERY_STATUS_LABELS, SELECT_CLASS } from "@/lib/labels";
import {
  useCreateInterviewQuestion,
  useDeleteInterviewQuestion,
  useInterviewQuestionDetail,
  useInterviewQuestions,
  useUpdateInterviewQuestion,
} from "./api";

interface QuestionDraft {
  question: string;
  category: string;
  answer_md: string;
  follow_up_md: string;
  mastery_status: MasteryStatus;
}

function toDraft(item: InterviewQuestion): QuestionDraft {
  return {
    question: item.question,
    category: item.category,
    answer_md: item.answer_md,
    follow_up_md: item.follow_up_md,
    mastery_status: item.mastery_status,
  };
}

interface ReviewSession {
  ids: string[];
  index: number;
  revealed: boolean;
  results: Record<string, MasteryStatus>;
}

interface ProjectInterviewTabProps {
  projectId: string;
  introShort: string;
  introLong: string;
  responsibilities: string;
  resume: string;
  initialDrawerId?: string | null;
  onJumpToTab: (tab: string, drawerId?: string) => void;
}

/** 第五个页签「面试准备」：严格限定当前项目范围，聚合口述材料/重点记录/题目CRUD 与本轮复习。 */
export function ProjectInterviewTab({
  projectId,
  introShort,
  introLong,
  responsibilities,
  resume,
  initialDrawerId,
  onJumpToTab,
}: ProjectInterviewTabProps) {
  const [categoryFilter, setCategoryFilter] = useState("");
  const [masteryFilter, setMasteryFilter] = useState<MasteryStatus | "">("");
  const [quickQuestion, setQuickQuestion] = useState("");
  const [quickCategory, setQuickCategory] = useState("架构设计");
  const [activeId, setActiveId] = useState<string | null>(initialDrawerId ?? null);
  const [draft, setDraft] = useState<QuestionDraft | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [review, setReview] = useState<ReviewSession | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (initialDrawerId) {
      setActiveId(initialDrawerId);
    }
  }, [initialDrawerId]);

  const allQuestions = useInterviewQuestions({ project_id: projectId });
  const questions = useInterviewQuestions({
    project_id: projectId,
    category: categoryFilter === "" ? null : categoryFilter,
    mastery_status: masteryFilter === "" ? null : masteryFilter,
  });
  const activeDetail = useInterviewQuestionDetail(activeId ?? "");
  const activeQuestion = activeDetail.data ?? null;

  const focusPitfalls = usePitfalls({ project_id: projectId, interview_focus_only: true });
  const allHarvests = useHarvests(projectId);
  const focusHarvests = useMemo(
    () => (allHarvests.data ?? []).filter((h) => h.is_interview_focus),
    [allHarvests.data],
  );

  const createQuestion = useCreateInterviewQuestion();
  const updateQuestion = useUpdateInterviewQuestion();
  const deleteQuestion = useDeleteInterviewQuestion();

  const categories = useMemo(() => {
    const set = new Set<string>();
    for (const q of allQuestions.data ?? []) {
      set.add(q.category);
    }
    return Array.from(set).sort();
  }, [allQuestions.data]);

  const onSave = useCallback(
    async (entityId: string, payload: QuestionDraft) => {
      await updateQuestion.mutateAsync({ id: entityId, input: payload });
    },
    [updateQuestion],
  );

  const autoSave = useAutoSave<QuestionDraft>({
    dirtyKey: activeQuestion ? `interview:${activeQuestion.id}` : "interview:none",
    onSave,
  });

  const hydratedIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (!activeQuestion) {
      hydratedIdRef.current = null;
      setDraft(null);
      return;
    }
    if (hydratedIdRef.current !== activeQuestion.id) {
      hydratedIdRef.current = activeQuestion.id;
      setDraft(toDraft(activeQuestion));
      setError(null);
    }
  }, [activeQuestion]);

  const patch = (partial: Partial<QuestionDraft>) => {
    if (!activeQuestion || !draft) {
      return;
    }
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(activeQuestion.id, next, projectId);
  };

  const submitQuick = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = quickQuestion.trim();
    if (trimmed === "" || createQuestion.isPending) {
      return;
    }
    try {
      setError(null);
      const created = await createQuestion.mutateAsync({
        project_id: projectId,
        question: trimmed,
        category: quickCategory.trim() || "general",
      });
      setQuickQuestion("");
      setActiveId(created.id);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleDelete = async () => {
    if (!activeQuestion) {
      return;
    }
    try {
      await deleteQuestion.mutateAsync(activeQuestion.id);
      autoSave.cancel();
      setConfirmDelete(false);
      setActiveId(null);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const startReview = (ids?: string[]) => {
    const queue = ids ?? (questions.data ?? []).map((q) => q.id);
    if (queue.length === 0) {
      setError("当前筛选条件下没有可复习的题目，请调整筛选或先新增题目。");
      return;
    }
    setError(null);
    setReview({ ids: queue, index: 0, revealed: false, results: {} });
  };

  const questionById = useMemo(
    () => new Map((allQuestions.data ?? []).map((q) => [q.id, q])),
    [allQuestions.data],
  );

  const reviewDone = review !== null && review.index >= review.ids.length;
  const currentReviewId = review && !reviewDone ? review.ids[review.index] : undefined;
  const currentReviewItem = currentReviewId ? questionById.get(currentReviewId) ?? null : null;

  const markReviewStatus = async (status: MasteryStatus) => {
    if (!review || !currentReviewItem) {
      return;
    }
    try {
      setError(null);
      await updateQuestion.mutateAsync({
        id: currentReviewItem.id,
        input: { mastery_status: status },
      });
      setReview({
        ...review,
        index: review.index + 1,
        revealed: false,
        results: { ...review.results, [currentReviewItem.id]: status },
      });
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <div className="flex flex-col gap-5">
      {/* 聚合口述材料与重点 */}
      <section className="grid grid-cols-1 gap-3 lg:grid-cols-2">
        <SummaryCard
          title="30 秒项目介绍"
          body={introShort}
          emptyText="尚未填写 30 秒介绍"
          onEdit={() => onJumpToTab("overview")}
        />
        <SummaryCard
          title="个人职责"
          body={responsibilities}
          emptyText="尚未填写个人职责"
          onEdit={() => onJumpToTab("overview")}
        />
        <SummaryCard
          title="3 分钟项目介绍"
          body={introLong}
          emptyText="尚未填写 3 分钟介绍"
          onEdit={() => onJumpToTab("overview")}
        />
        <SummaryCard
          title="简历项目描述"
          body={resume}
          emptyText="尚未填写完整简历描述"
          onEdit={() => onJumpToTab("overview")}
        />
      </section>

      <section className="grid grid-cols-1 gap-3 lg:grid-cols-2">
        <div className="flex flex-col gap-2 rounded-lg border bg-card p-4">
          <div className="flex items-center justify-between">
            <h3 className="flex items-center gap-1.5 text-sm font-semibold">
              <Star className="size-3.5 text-amber-500" />
              重点难题（{focusPitfalls.data?.length ?? 0}）
            </h3>
            <Button variant="ghost" size="xs" onClick={() => onJumpToTab("pitfalls")}>
              去标记
            </Button>
          </div>
          {(focusPitfalls.data?.length ?? 0) === 0 ? (
            <p className="text-xs text-muted-foreground">尚未在踩坑记录中标记面试重点。</p>
          ) : (
            <ul className="divide-y text-xs">
              {focusPitfalls.data?.map((item) => (
                <li key={item.id} className="flex items-center justify-between py-1.5">
                  <button
                    type="button"
                    onClick={() => onJumpToTab("pitfalls", item.id)}
                    className="truncate text-left font-medium hover:underline"
                  >
                    {item.title}
                  </button>
                  <ArrowRight className="size-3 shrink-0 text-muted-foreground" />
                </li>
              ))}
            </ul>
          )}
        </div>

        <div className="flex flex-col gap-2 rounded-lg border bg-card p-4">
          <div className="flex items-center justify-between">
            <h3 className="flex items-center gap-1.5 text-sm font-semibold">
              <Star className="size-3.5 text-amber-500" />
              重点亮点（{focusHarvests.length}）
            </h3>
            <Button variant="ghost" size="xs" onClick={() => onJumpToTab("harvests")}>
              去标记
            </Button>
          </div>
          {focusHarvests.length === 0 ? (
            <p className="text-xs text-muted-foreground">尚未在项目亮点中标记面试重点。</p>
          ) : (
            <ul className="divide-y text-xs">
              {focusHarvests.map((item) => (
                <li key={item.id} className="flex items-center justify-between py-1.5">
                  <button
                    type="button"
                    onClick={() => onJumpToTab("harvests", item.id)}
                    className="truncate text-left font-medium hover:underline"
                  >
                    {item.title}
                  </button>
                  <ArrowRight className="size-3 shrink-0 text-muted-foreground" />
                </li>
              ))}
            </ul>
          )}
        </div>
      </section>

      {/* 本轮复习面板 */}
      {review && (
        <section className="flex flex-col gap-3 rounded-lg border-2 border-primary/40 bg-card p-5">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-semibold">
              {reviewDone
                ? "本轮复习完成"
                : `本轮复习 · ${review.index + 1} / ${review.ids.length}`}
            </h3>
            <Button variant="ghost" size="xs" onClick={() => setReview(null)}>
              <X className="size-3.5" />
              退出复习
            </Button>
          </div>

          {reviewDone ? (
            (() => {
              const reviewAgainIds = review.ids.filter(
                (id) => review.results[id] === "review",
              );
              const masteredCount = review.ids.filter(
                (id) => review.results[id] === "mastered",
              ).length;
              return (
                <div className="flex flex-col gap-3 text-sm">
                  <div className="flex flex-wrap gap-4 text-xs text-muted-foreground">
                    <span className="inline-flex items-center gap-1 text-emerald-600 dark:text-emerald-400">
                      <CheckCircle2 className="size-3.5" />
                      已掌握：{masteredCount}
                    </span>
                    <span className="inline-flex items-center gap-1 text-amber-600 dark:text-amber-400">
                      <RotateCcw className="size-3.5" />
                      需继续复习：{reviewAgainIds.length}
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    {reviewAgainIds.length > 0 && (
                      <Button size="sm" onClick={() => startReview(reviewAgainIds)}>
                        继续复习待巩固题目（{reviewAgainIds.length}）
                      </Button>
                    )}
                    <Button variant="outline" size="sm" onClick={() => setReview(null)}>
                      返回题目列表
                    </Button>
                  </div>
                </div>
              );
            })()
          ) : currentReviewItem ? (
            <div className="flex flex-col gap-4">
              <div>
                <Badge variant="secondary" className="mb-2 text-[10px]">
                  {currentReviewItem.category}
                </Badge>
                <p className="text-base font-semibold">{currentReviewItem.question}</p>
              </div>

              {review.revealed ? (
                <div className="flex flex-col gap-3 rounded-md border bg-muted/30 p-4 text-sm">
                  <div>
                    <p className="mb-1 text-xs font-medium text-muted-foreground">参考回答</p>
                    {currentReviewItem.answer_md.trim() !== "" ? (
                      <pre className="font-sans text-xs leading-relaxed whitespace-pre-wrap">
                        {currentReviewItem.answer_md}
                      </pre>
                    ) : (
                      <button
                        type="button"
                        onClick={() => setActiveId(currentReviewItem.id)}
                        className="text-xs text-primary hover:underline"
                      >
                        暂无回答，点击补充答案
                      </button>
                    )}
                  </div>
                  {currentReviewItem.follow_up_md.trim() !== "" && (
                    <div className="border-t pt-2">
                      <p className="mb-1 text-xs font-medium text-muted-foreground">延伸追问</p>
                      <pre className="font-sans text-xs leading-relaxed whitespace-pre-wrap">
                        {currentReviewItem.follow_up_md}
                      </pre>
                    </div>
                  )}
                  <div className="flex flex-wrap gap-2 pt-2">
                    <Button
                      size="sm"
                      disabled={updateQuestion.isPending}
                      onClick={() => void markReviewStatus("mastered")}
                    >
                      已掌握，下一题
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={updateQuestion.isPending}
                      onClick={() => void markReviewStatus("review")}
                    >
                      需要复习，下一题
                    </Button>
                  </div>
                </div>
              ) : (
                <div>
                  <Button
                    size="sm"
                    onClick={() => setReview({ ...review, revealed: true })}
                  >
                    查看答案
                  </Button>
                </div>
              )}
            </div>
          ) : (
            <div className="flex items-center gap-2 text-xs text-muted-foreground">
              <span>该题目已被删除。</span>
              <Button
                variant="outline"
                size="xs"
                onClick={() => setReview({ ...review, index: review.index + 1, revealed: false })}
              >
                跳过
              </Button>
            </div>
          )}
        </section>
      )}

      {/* 题目列表与筛选 */}
      <section className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-sm font-semibold">
            面试题库（{questions.data?.length ?? 0}）
          </h3>
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="按分类筛选面试题"
              className={SELECT_CLASS}
              value={categoryFilter}
              onChange={(e) => setCategoryFilter(e.target.value)}
            >
              <option value="">全部分类</option>
              {categories.map((cat) => (
                <option key={cat} value={cat}>
                  {cat}
                </option>
              ))}
            </select>
            <select
              aria-label="按掌握情况筛选面试题"
              className={SELECT_CLASS}
              value={masteryFilter}
              onChange={(e) => setMasteryFilter(e.target.value as MasteryStatus | "")}
            >
              <option value="">全部掌握度</option>
              {(Object.keys(MASTERY_STATUS_LABELS) as MasteryStatus[]).map((m) => (
                <option key={m} value={m}>
                  {MASTERY_STATUS_LABELS[m]}
                </option>
              ))}
            </select>
            <Button
              size="sm"
              variant="secondary"
              disabled={(questions.data?.length ?? 0) === 0}
              onClick={() => startReview()}
            >
              <Play className="size-3.5" />
              开始复习
            </Button>
          </div>
        </div>

        <form onSubmit={submitQuick} className="flex flex-wrap gap-2">
          <Input
            value={quickCategory}
            onChange={(e) => setQuickCategory(e.target.value)}
            placeholder="分类"
            aria-label="题目分类"
            className="w-28 text-xs"
          />
          <Input
            data-quick-create
            value={quickQuestion}
            onChange={(e) => setQuickQuestion(e.target.value)}
            placeholder="输入本项目高频面试题，回车新建（默认待准备）…"
            aria-label="新面试题"
            className="min-w-60 flex-1"
          />
          <Button type="submit" size="sm" disabled={quickQuestion.trim() === "" || createQuestion.isPending}>
            <Plus className="size-4" />
            添加题目
          </Button>
        </form>

        {error !== null && <p role="alert" className="text-xs text-destructive">{error}</p>}

        {questions.data?.length === 0 ? (
          <div className="rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">
            暂无符合条件的面试题。在上方输入问题即可快速录入。
          </div>
        ) : (
          <ul className="divide-y rounded-lg border bg-card">
            {questions.data?.map((item) => (
              <li key={item.id} className="flex items-center justify-between gap-3 px-4 py-3 hover:bg-muted/30">
                <button
                  type="button"
                  onClick={() => setActiveId(item.id)}
                  className="flex min-w-0 flex-1 flex-col gap-1 text-left"
                >
                  <span className="truncate text-sm font-medium">{item.question}</span>
                  <span className="text-[11px] text-muted-foreground">
                    {item.category} · 更新 {formatShortDate(item.updated_at)}
                    {item.answer_md.trim() === "" ? " · 待补回答" : ""}
                  </span>
                </button>
                <Badge variant={item.mastery_status === "mastered" ? "default" : "secondary"}>
                  {MASTERY_STATUS_LABELS[item.mastery_status]}
                </Badge>
              </li>
            ))}
          </ul>
        )}
      </section>

      <Sheet open={activeId !== null} onOpenChange={(open) => !open && setActiveId(null)}>
        <SheetContent className="max-w-2xl">
          {activeQuestion && draft && hydratedIdRef.current === activeQuestion.id ? (
            <>
              <SheetHeader>
                <div className="flex items-center justify-between gap-2">
                  <SheetTitle className="flex-1">
                    <Input
                      value={draft.question}
                      onChange={(e) => patch({ question: e.target.value })}
                      className="h-8 border-transparent px-1 text-base font-semibold shadow-none hover:border-input focus-visible:border-ring"
                      aria-label="题目"
                    />
                  </SheetTitle>
                  <SaveIndicator state={autoSave.saveState} error={autoSave.saveError} />
                </div>
                <SheetDescription className="pl-1">项目内面试题与复习答案</SheetDescription>
              </SheetHeader>

              <div className="flex flex-1 flex-col gap-4 overflow-y-auto p-5">
                <div className="grid grid-cols-2 gap-3">
                  <div className="flex flex-col gap-1">
                    <Label>分类</Label>
                    <Input
                      value={draft.category}
                      onChange={(e) => patch({ category: e.target.value })}
                      className="h-8 text-xs"
                    />
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label>掌握情况</Label>
                    <select
                      className={SELECT_CLASS}
                      value={draft.mastery_status}
                      onChange={(e) => patch({ mastery_status: e.target.value as MasteryStatus })}
                    >
                      {(Object.keys(MASTERY_STATUS_LABELS) as MasteryStatus[]).map((m) => (
                        <option key={m} value={m}>
                          {MASTERY_STATUS_LABELS[m]}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                <section className="flex flex-col gap-1.5">
                  <Label>回答正文（支持代码块与截图）</Label>
                  <MarkdownEditor
                    docKey={`interview:${activeQuestion.id}:answer`}
                    value={draft.answer_md}
                    onChange={(answer_md) => patch({ answer_md })}
                    placeholder="先给结论，再展开原理、取舍与验证结果…"
                    compact
                  />
                </section>

                <section className="flex flex-col gap-1.5">
                  <Label>延伸追问（可选）</Label>
                  <MarkdownEditor
                    docKey={`interview:${activeQuestion.id}:followup`}
                    value={draft.follow_up_md}
                    onChange={(follow_up_md) => patch({ follow_up_md })}
                    placeholder="面试官可能继续追问的边界条件或对比…"
                    compact
                  />
                </section>

                <LinkedNotesPanel
                  sourceType="interview_question"
                  sourceId={activeQuestion.id}
                  returnPath={`/projects/${projectId}?tab=interview&drawer=${activeQuestion.id}`}
                />
              </div>

              <div className="flex items-center justify-between border-t px-5 py-3">
                <Button variant="destructive" size="sm" onClick={() => setConfirmDelete(true)}>
                  <Trash2 className="size-3.5" />
                  删除
                </Button>
                <InterviewAiButton
                  questionId={activeQuestion.id}
                  onBeforeRun={() => autoSave.flushNow()}
                  onAppendFollowUps={(text) =>
                    patch({
                      follow_up_md: draft.follow_up_md.trim()
                        ? `${draft.follow_up_md.trim()}\n\n${text}`
                        : text,
                    })
                  }
                />
              </div>
            </>
          ) : (
            <SheetHeader>
              <SheetTitle>面试题详情</SheetTitle>
              <SheetDescription>
                {activeDetail.isError ? toIpcError(activeDetail.error).message : "正在加载题目…"}
              </SheetDescription>
            </SheetHeader>
          )}
        </SheetContent>
      </Sheet>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="删除面试题"
        description="删除后无法恢复，关联的全文索引也会同步清理。"
        confirmLabel="删除"
        destructive
        pending={deleteQuestion.isPending}
        onConfirm={handleDelete}
      />
    </div>
  );
}

function SummaryCard({
  title,
  body,
  emptyText,
  onEdit,
}: {
  title: string;
  body: string;
  emptyText: string;
  onEdit: () => void;
}) {
  return (
    <div className="flex flex-col gap-1.5 rounded-lg border bg-card p-3.5">
      <div className="flex items-center justify-between">
        <span className="text-xs font-semibold">{title}</span>
        <Button variant="ghost" size="xs" onClick={onEdit}>
          {body.trim() === "" ? "去填写" : "编辑"}
        </Button>
      </div>
      {body.trim() === "" ? (
        <p className="text-xs text-muted-foreground/70">{emptyText}</p>
      ) : (
        <p className="line-clamp-3 text-xs leading-relaxed text-muted-foreground whitespace-pre-wrap">
          {body}
        </p>
      )}
    </div>
  );
}
