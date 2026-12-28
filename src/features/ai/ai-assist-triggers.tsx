import { useState } from "react";
import { Loader2, Plus, Sparkles } from "lucide-react";
import type {
  AiHarvestPolish,
  AiInterviewReview,
  AiNoteAnalysis,
  AiPitfallAnalysis,
} from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useCreateInterviewQuestion } from "@/features/interviews/api";
import { toIpcError } from "@/lib/ipc";
import {
  useAiAnalyzeNote,
  useAiAnalyzePitfall,
  useAiPolishHarvest,
  useAiReviewInterviewAnswer,
} from "./api";

/** ② 踩坑抽屉：AI 提炼口述要点与候选面试追问（可一键写入项目面试题库）。 */
export function PitfallAiButton({
  pitfallId,
  projectId,
  onBeforeRun,
}: {
  pitfallId: string;
  projectId: string | null;
  onBeforeRun?: () => Promise<void>;
}) {
  const analyze = useAiAnalyzePitfall();
  const createQuestion = useCreateInterviewQuestion();
  const [open, setOpen] = useState(false);
  const [result, setResult] = useState<AiPitfallAnalysis | null>(null);
  const [added, setAdded] = useState<Set<number>>(() => new Set());
  const [error, setError] = useState<string | null>(null);

  const run = async () => {
    try {
      setError(null);
      setAdded(new Set());
      if (onBeforeRun) {
        await onBeforeRun();
      }
      setResult(await analyze.mutateAsync(pitfallId));
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const addToBank = async (idx: number) => {
    const item = result?.suggested_questions?.[idx];
    if (!projectId || !item) return;
    try {
      setError(null);
      await createQuestion.mutateAsync({
        project_id: projectId,
        question: item.question,
        category: item.category,
        answer_md: item.answer_outline_md,
      });
      setAdded((prev) => new Set(prev).add(idx));
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="sm"
        onClick={() => {
          setOpen(true);
          if (!result && !analyze.isPending) {
            void run();
          }
        }}
      >
        <Sparkles className="size-3.5" />
        AI 提炼追问
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-xl">
          <DialogHeader>
            <DialogTitle>AI 踩坑复盘与面试追问</DialogTitle>
            <DialogDescription>
              基于当前排错记录提炼口述要点与高概率追问，缺失数据标注 `[待补充]`。
            </DialogDescription>
          </DialogHeader>
          <div className="flex justify-end">
            <Button variant="outline" size="xs" disabled={analyze.isPending} onClick={() => void run()}>
              {analyze.isPending && <Loader2 className="size-3 animate-spin" />}
              重新分析
            </Button>
          </div>
          {error !== null && <p role="alert" className="text-xs text-destructive">{error}</p>}
          {analyze.isPending && <p className="text-xs text-muted-foreground">正在分析排错记录…</p>}
          {result && (
            <div className="flex max-h-[55vh] flex-col gap-3 overflow-y-auto text-xs">
              {(result.summary_points?.length ?? 0) > 0 && (
                <section className="rounded-md border bg-muted/20 p-3">
                  <p className="font-semibold">口述要点</p>
                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                    {(result.summary_points ?? []).map((pt, i) => <li key={i}>{pt}</li>)}
                  </ul>
                </section>
              )}
              {(result.suggested_questions ?? []).map((q, idx) => (
                <section key={idx} className="flex flex-col gap-1.5 rounded-md border bg-card p-3">
                  <div className="flex items-start justify-between gap-2">
                    <p className="font-medium">{q.question}</p>
                    <Badge variant="secondary">{q.category}</Badge>
                  </div>
                  <p className="whitespace-pre-wrap text-muted-foreground">{q.answer_outline_md}</p>
                  {projectId && (
                    <div className="flex justify-end">
                      <Button
                        size="xs"
                        variant={added.has(idx) ? "secondary" : "outline"}
                        disabled={added.has(idx) || createQuestion.isPending}
                        onClick={() => void addToBank(idx)}
                      >
                        <Plus className="size-3" />
                        {added.has(idx) ? "已加入面试题库" : "加入本项目面试题"}
                      </Button>
                    </div>
                  )}
                </section>
              ))}
            </div>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}

/** ③ 项目亮点抽屉：AI 生成多角度单条简历描述候选。 */
export function HarvestAiButton({
  harvestId,
  onPickLine,
  onBeforeRun,
}: {
  harvestId: string;
  onPickLine: (line: string) => void;
  onBeforeRun?: () => Promise<void>;
}) {
  const polish = useAiPolishHarvest();
  const [open, setOpen] = useState(false);
  const [result, setResult] = useState<AiHarvestPolish | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = async () => {
    try {
      setError(null);
      if (onBeforeRun) {
        await onBeforeRun();
      }
      setResult(await polish.mutateAsync(harvestId));
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <>
      <Button
        type="button"
        variant="ghost"
        size="xs"
        onClick={() => {
          setOpen(true);
          if (!result && !polish.isPending) {
            void run();
          }
        }}
      >
        <Sparkles className="size-3" />
        AI 润色
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>AI 简历描述润色</DialogTitle>
            <DialogDescription>
              基于当前亮点事实生成多角度候选，绝不编造数字。点击「采用」填入单条简历描述。
            </DialogDescription>
          </DialogHeader>
          {error !== null && <p role="alert" className="text-xs text-destructive">{error}</p>}
          {polish.isPending && <p className="text-xs text-muted-foreground">正在打磨表述…</p>}
          {result && (
            <div className="flex max-h-[55vh] flex-col gap-2.5 overflow-y-auto text-xs">
              {(result.candidates ?? []).map((cand, idx) => (
                <div key={idx} className="flex flex-col gap-1.5 rounded-md border bg-card p-3">
                  <div className="flex items-center justify-between gap-2">
                    <Badge variant="secondary">{cand.focus}</Badge>
                    <Button
                      size="xs"
                      onClick={() => {
                        onPickLine(cand.line);
                        setOpen(false);
                      }}
                    >
                      采用此条
                    </Button>
                  </div>
                  <p className="leading-relaxed text-foreground">{cand.line}</p>
                </div>
              ))}
              {(result.missing_evidence?.length ?? 0) > 0 && (
                <div className="rounded-md border border-dashed bg-muted/20 p-2.5">
                  <p className="font-medium">建议补全的证据：</p>
                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                    {(result.missing_evidence ?? []).map((m, i) => <li key={i}>{m}</li>)}
                  </ul>
                </div>
              )}
            </div>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}

/** ④ 面试题抽屉：AI 模拟面试官点评回答并生成深挖追问。 */
export function InterviewAiButton({
  questionId,
  onAppendFollowUps,
  onBeforeRun,
}: {
  questionId: string;
  onAppendFollowUps: (text: string) => void;
  onBeforeRun?: () => Promise<void>;
}) {
  const review = useAiReviewInterviewAnswer();
  const [open, setOpen] = useState(false);
  const [result, setResult] = useState<AiInterviewReview | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = async () => {
    try {
      setError(null);
      if (onBeforeRun) {
        await onBeforeRun();
      }
      setResult(await review.mutateAsync(questionId));
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="sm"
        onClick={() => {
          setOpen(true);
          if (!result && !review.isPending) {
            void run();
          }
        }}
      >
        <Sparkles className="size-3.5" />
        AI 点评回答
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-xl">
          <DialogHeader>
            <DialogTitle>AI 面试官点评</DialogTitle>
            <DialogDescription>
              诊断结论清晰度、原理深度与证据缺口，并提供追问清单。
            </DialogDescription>
          </DialogHeader>
          {error !== null && <p role="alert" className="text-xs text-destructive">{error}</p>}
          {review.isPending && <p className="text-xs text-muted-foreground">正在评估回答…</p>}
          {result && (
            <div className="flex max-h-[55vh] flex-col gap-3 overflow-y-auto text-xs">
              <p className="rounded-md border bg-muted/30 p-2.5 font-medium">{result.verdict}</p>
              {(result.strengths?.length ?? 0) > 0 && (
                <div>
                  <p className="font-semibold text-emerald-600 dark:text-emerald-400">亮点</p>
                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                    {(result.strengths ?? []).map((s, i) => <li key={i}>{s}</li>)}
                  </ul>
                </div>
              )}
              {(result.gaps?.length ?? 0) > 0 && (
                <div>
                  <p className="font-semibold text-amber-600 dark:text-amber-400">缺口与风险</p>
                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                    {(result.gaps ?? []).map((g, i) => <li key={i}>{g}</li>)}
                  </ul>
                </div>
              )}
              {result.improved_outline_md.trim() !== "" && (
                <div className="rounded-md border bg-card p-3">
                  <p className="font-semibold">优化回答提纲</p>
                  <pre className="mt-1 whitespace-pre-wrap font-sans leading-relaxed text-muted-foreground">
                    {result.improved_outline_md}
                  </pre>
                </div>
              )}
              {(result.follow_ups?.length ?? 0) > 0 && (
                <div className="rounded-md border bg-card p-3">
                  <div className="flex items-center justify-between gap-2">
                    <p className="font-semibold">可能遭遇的延伸追问</p>
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={() => {
                        onAppendFollowUps(
                          (result.follow_ups ?? []).map((f) => `- ${f}`).join("\n"),
                        );
                        setOpen(false);
                      }}
                    >
                      追加到追问栏
                    </Button>
                  </div>
                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                    {(result.follow_ups ?? []).map((f, i) => <li key={i}>{f}</li>)}
                  </ul>
                </div>
              )}
            </div>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}

/** ⑤ 知识库笔记：AI 摘要提炼、自测题生成与已有技术栈标签推荐。 */
export function NoteAiButton({
  noteId,
  onAppendSummary,
  onApplySkillIds,
  onBeforeRun,
}: {
  noteId: string;
  onAppendSummary: (md: string) => void;
  onApplySkillIds: (skillIds: string[]) => void;
  onBeforeRun?: () => Promise<void>;
}) {
  const analyze = useAiAnalyzeNote();
  const [open, setOpen] = useState(false);
  const [result, setResult] = useState<AiNoteAnalysis | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = async () => {
    try {
      setError(null);
      if (onBeforeRun) {
        await onBeforeRun();
      }
      setResult(await analyze.mutateAsync(noteId));
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="sm"
        onClick={() => {
          setOpen(true);
          if (!result && !analyze.isPending) {
            void run();
          }
        }}
      >
        <Sparkles className="size-3.5" />
        AI 整理
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-xl">
          <DialogHeader>
            <DialogTitle>AI 笔记摘要与标签建议</DialogTitle>
            <DialogDescription>
              提炼核心要点、自测问题，并仅从你已有技术栈词典中推荐相关标签。
            </DialogDescription>
          </DialogHeader>
          {error !== null && <p role="alert" className="text-xs text-destructive">{error}</p>}
          {analyze.isPending && <p className="text-xs text-muted-foreground">正在整理笔记…</p>}
          {result && (
            <div className="flex max-h-[55vh] flex-col gap-3 overflow-y-auto text-xs">
              <div className="rounded-md border bg-card p-3">
                <p className="font-semibold">核心摘要</p>
                <pre className="mt-1 whitespace-pre-wrap font-sans leading-relaxed text-muted-foreground">
                  {result.summary_md}
                </pre>
              </div>
              {(result.self_test_questions?.length ?? 0) > 0 && (
                <div className="rounded-md border bg-card p-3">
                  <p className="font-semibold">自测问题</p>
                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                    {(result.self_test_questions ?? []).map((q, i) => <li key={i}>{q}</li>)}
                  </ul>
                </div>
              )}
              {(result.suggested_skill_ids?.length ?? 0) > 0 && (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border bg-muted/20 p-3">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="font-medium">推荐标签：</span>
                    {(result.suggested_skill_names ?? []).map((n) => (
                      <Badge key={n} variant="secondary">{n}</Badge>
                    ))}
                  </div>
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() => onApplySkillIds(result.suggested_skill_ids ?? [])}
                  >
                    一键绑定标签
                  </Button>
                </div>
              )}
              <div className="flex justify-end">
                <Button
                  size="sm"
                  onClick={() => {
                    const selfTests = result.self_test_questions ?? [];
                    const block = [
                      "## AI 摘要",
                      result.summary_md.trim(),
                      selfTests.length > 0
                        ? `### 自测问题\n${selfTests.map((q) => `- ${q}`).join("\n")}`
                        : "",
                    ]
                      .filter(Boolean)
                      .join("\n\n");
                    onAppendSummary(block);
                    setOpen(false);
                  }}
                >
                  追加摘要到文末
                </Button>
              </div>
            </div>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}
