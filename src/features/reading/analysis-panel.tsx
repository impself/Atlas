import { useEffect, useState } from "react";
import { Check, Copy, Image as ImageIcon, Loader2, RefreshCw, Sparkles, Tag } from "lucide-react";
import type {
  AnalysisMode,
  ArticleAnalysis,
  EvidenceItem,
  ReadingFeedbackRating,
  ReadingVerdict,
} from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import {
  useArticleAnalyses,
  useArticleClassification,
  useClearReadingFeedback,
  useReadingCategories,
  useReadingFeedback,
  useReadingTaskStore,
  useSetArticleCategory,
  useSetReadingFeedback,
  useStartArticleAnalysis,
  useStartArticleClassification,
} from "./ai-api";
import { ArticleLinksSection } from "./article-links-section";
import { formatReadingDate } from "./reading-helpers";
import { MarkdownViewer } from "./markdown-viewer";

const VERDICT_LABELS: Record<ReadingVerdict, string> = {
  read: "建议精读",
  skim: "建议略读",
  skip: "建议跳过",
};

const FEEDBACK_OPTIONS: ReadonlyArray<{ value: ReadingFeedbackRating; label: string }> = [
  { value: "useful", label: "有用" },
  { value: "not_useful", label: "当前无用" },
  { value: "misjudged", label: "判断有误" },
  { value: "mastered", label: "已掌握" },
];

interface AnalysisPanelProps {
  articleId: string;
  imageCount: number;
  onLocateEvidence: (item: EvidenceItem) => void;
}

export function AnalysisPanel({
  articleId,
  imageCount,
  onLocateEvidence,
}: AnalysisPanelProps) {
  const analyses = useArticleAnalyses(articleId);
  const classification = useArticleClassification(articleId);
  const categories = useReadingCategories();
  const feedback = useReadingFeedback(articleId);
  const tasks = useReadingTaskStore((s) => s.tasks);
  const streams = useReadingTaskStore((s) => s.streams);

  const startAnalysis = useStartArticleAnalysis();
  const startClassify = useStartArticleClassification();
  const setCategory = useSetArticleCategory();
  const saveFeedback = useSetReadingFeedback();
  const clearFeedback = useClearReadingFeedback();

  const [selectedId, setSelectedId] = useState<string>("");
  const [includeImages, setIncludeImages] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [fbRating, setFbRating] = useState<ReadingFeedbackRating>("useful");
  const [fbNote, setFbNote] = useState("");
  const [fbNotice, setFbNotice] = useState<string | null>(null);

  useEffect(() => {
    setSelectedId("");
    setError(null);
    setFbNotice(null);
  }, [articleId]);

  useEffect(() => {
    if (feedback.data) {
      setFbRating(feedback.data.rating);
      setFbNote(feedback.data.note);
    } else if (feedback.data === null) {
      setFbRating("useful");
      setFbNote("");
    }
  }, [feedback.data]);

  const list = analyses.data ?? [];
  const activeAnalysis: ArticleAnalysis | null =
    list.find((a) => a.id === selectedId) ?? list[0] ?? null;

  const runningTask = tasks.find(
    (t) =>
      t.article_id === articleId &&
      (t.kind === "card" || t.kind === "analysis" || t.kind === "classify") &&
      (t.state === "queued" || t.state === "running" || t.state === "saving"),
  );
  const streamPreview = runningTask ? (streams[runningTask.id] ?? "") : "";

  const handleStart = async (mode: AnalysisMode) => {
    setError(null);
    try {
      await startAnalysis.mutateAsync({
        articleId,
        mode,
        includeImages: imageCount > 0 && includeImages,
      });
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const handleClassify = async () => {
    setError(null);
    try {
      await startClassify.mutateAsync(articleId);
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const handleCategoryChange = async (cat: string) => {
    setError(null);
    try {
      await setCategory.mutateAsync({ articleId, category: cat });
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const handleCopy = async () => {
    if (!activeAnalysis) {
      return;
    }
    try {
      await navigator.clipboard.writeText(activeAnalysis.markdown);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      setError("复制失败");
    }
  };

  const handleSaveFeedback = async () => {
    setError(null);
    setFbNotice(null);
    try {
      await saveFeedback.mutateAsync({ articleId, rating: fbRating, note: fbNote });
      setFbNotice("反馈已保存");
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const handleClearFeedback = async () => {
    setError(null);
    setFbNotice(null);
    try {
      await clearFeedback.mutateAsync(articleId);
      setFbNotice("已清除反馈");
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const cls = classification.data;
  const catList = categories.data ?? [];

  return (
    <div className="flex h-full min-h-0 flex-col gap-4 overflow-y-auto p-4 text-sm">
      <section className="space-y-2.5">
        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            size="sm"
            disabled={Boolean(runningTask) || startAnalysis.isPending}
            onClick={() => void handleStart("card")}
          >
            <Sparkles className="mr-1.5 size-3.5" />
            生成阅读卡
          </Button>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={Boolean(runningTask) || startAnalysis.isPending}
            onClick={() => void handleStart("deep")}
          >
            深入分析
          </Button>
          {imageCount > 0 && (
            <label className="flex cursor-pointer items-center gap-1.5 text-xs text-muted-foreground select-none">
              <input
                type="checkbox"
                checked={includeImages}
                onChange={(e) => setIncludeImages(e.target.checked)}
                className="accent-primary"
              />
              <ImageIcon className="size-3.5" />
              <span>附带图片</span>
            </label>
          )}
        </div>

        {runningTask && (
          <div className="rounded-md border bg-muted/40 p-2.5 text-xs">
            <div className="flex items-center gap-1.5 font-medium">
              <Loader2 className="size-3.5 animate-spin text-primary" />
              <span>{runningTask.message}</span>
            </div>
            {streamPreview && (
              <pre className="mt-2 max-h-28 overflow-y-auto rounded bg-background/80 p-2 font-mono text-[11px] whitespace-pre-wrap text-muted-foreground">
                {streamPreview}
              </pre>
            )}
          </div>
        )}
        {error && <p className="text-xs text-destructive">{error}</p>}
      </section>

      <section className="space-y-2 rounded-md border bg-card p-3">
        <div className="flex items-center justify-between gap-2">
          <span className="flex items-center gap-1.5 text-xs font-medium text-muted-foreground">
            <Tag className="size-3.5" />
            分类与标签
          </span>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            className="h-7 px-2 text-xs"
            disabled={Boolean(runningTask) || startClassify.isPending}
            onClick={() => void handleClassify()}
          >
            <RefreshCw className="mr-1 size-3" />
            智能分类
          </Button>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Select
            value={cls?.category ?? ""}
            onValueChange={(v) => void handleCategoryChange(v)}
            disabled={Boolean(runningTask)}
          >
            <SelectTrigger className="h-8 w-36 text-xs" aria-label="文章分类">
              <SelectValue placeholder="选择分类" />
            </SelectTrigger>
            <SelectContent>
              {catList.map((cat) => (
                <SelectItem key={cat.id} value={cat.id}>
                  {cat.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          {cls?.manual && (
            <Badge variant="outline" className="text-[11px] font-normal">
              手动选定
            </Badge>
          )}
        </div>

        {cls && cls.tags.length > 0 && (
          <div className="flex flex-wrap gap-1.5 pt-1">
            {cls.tags.map((tag) => (
              <Badge key={tag} variant="secondary" className="text-[11px] font-normal">
                {tag}
              </Badge>
            ))}
          </div>
        )}
      </section>

      {list.length > 0 && activeAnalysis && (
        <section className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <Select value={activeAnalysis.id} onValueChange={setSelectedId}>
              <SelectTrigger className="h-8 max-w-56 text-xs" aria-label="历史报告">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {list.map((item) => (
                  <SelectItem key={item.id} value={item.id}>
                    {item.mode === "card" ? "阅读卡" : "深入分析"} ·{" "}
                    {formatReadingDate(item.created_at)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Button
              type="button"
              size="sm"
              variant="ghost"
              className="h-8 px-2 text-xs"
              onClick={() => void handleCopy()}
            >
              {copied ? <Check className="mr-1 size-3.5 text-emerald-600" /> : <Copy className="mr-1 size-3.5" />}
              复制
            </Button>
          </div>

          <div className="rounded-md border bg-card p-3 space-y-2">
            <div className="flex flex-wrap items-center gap-2">
              <Badge
                variant={
                  activeAnalysis.reading_verdict === "read"
                    ? "default"
                    : activeAnalysis.reading_verdict === "skim"
                      ? "secondary"
                      : "outline"
                }
              >
                {VERDICT_LABELS[activeAnalysis.reading_verdict]}
              </Badge>
              <span className="text-[11px] text-muted-foreground">{activeAnalysis.model_name}</span>
              {activeAnalysis.image_count > 0 && (
                <Badge variant="outline" className="text-[11px] font-normal">
                  含 {activeAnalysis.image_count} 张图
                </Badge>
              )}
            </div>
            <p className="text-xs leading-relaxed text-foreground/90">{activeAnalysis.reason}</p>
          </div>

          <div className="grid gap-1.5 rounded-md border bg-muted/25 p-3 text-xs leading-relaxed">
            <div>
              <span className="font-medium text-foreground">质量：</span>
              <span className="text-muted-foreground">{activeAnalysis.assessment.quality}</span>
            </div>
            <div>
              <span className="font-medium text-foreground">相关性：</span>
              <span className="text-muted-foreground">{activeAnalysis.assessment.relevance}</span>
            </div>
            <div>
              <span className="font-medium text-foreground">收获：</span>
              <span className="text-muted-foreground">{activeAnalysis.assessment.gain}</span>
            </div>
            <div>
              <span className="font-medium text-foreground">建议路径：</span>
              <span className="text-muted-foreground">{activeAnalysis.assessment.readingPath}</span>
            </div>
            <div>
              <span className="font-medium text-foreground">限制：</span>
              <span className="text-muted-foreground">{activeAnalysis.assessment.limitations}</span>
            </div>
          </div>

          <div className="rounded-md border bg-card p-3">
            <MarkdownViewer markdown={activeAnalysis.markdown} fontSize="sm" />
          </div>

          <div className="space-y-1.5">
            <h4 className="text-xs font-medium text-muted-foreground">原文依据</h4>
            {activeAnalysis.evidence.map((ev, idx) => (
              <button
                key={`${ev.blockId}-${idx}`}
                type="button"
                onClick={() => onLocateEvidence(ev)}
                className="w-full rounded-md border bg-card p-2.5 text-left text-xs transition-colors hover:border-ring hover:bg-accent/40"
              >
                <blockquote className="border-l-2 border-primary/50 pl-2 text-foreground/90">
                  {ev.quote}
                </blockquote>
                <p className="mt-1.5 text-muted-foreground">{ev.note}</p>
              </button>
            ))}
          </div>
        </section>
      )}

      <ArticleLinksSection articleId={articleId} />

      <section className="space-y-2 rounded-md border bg-card p-3">
        <div className="flex items-center justify-between">
          <span className="text-xs font-medium text-muted-foreground">阅读反馈</span>
          {feedback.data && (
            <button
              type="button"
              onClick={() => void handleClearFeedback()}
              className="text-xs text-muted-foreground hover:text-destructive"
            >
              清除
            </button>
          )}
        </div>
        <div className="flex flex-wrap gap-1.5">
          {FEEDBACK_OPTIONS.map((opt) => (
            <button
              key={opt.value}
              type="button"
              onClick={() => setFbRating(opt.value)}
              className={cn(
                "rounded-md border px-2.5 py-1 text-xs transition-colors",
                fbRating === opt.value
                  ? "border-primary bg-primary text-primary-foreground"
                  : "bg-background hover:bg-muted",
              )}
            >
              {opt.label}
            </button>
          ))}
        </div>
        <Textarea
          value={fbNote}
          onChange={(e) => setFbNote(e.target.value)}
          placeholder="填写对本文或建议的补充说明"
          rows={2}
          className="text-xs"
        />
        <div className="flex items-center justify-between gap-2">
          <Input
            readOnly
            value={fbNotice ?? ""}
            className={cn(
              "h-7 border-0 bg-transparent px-0 text-xs text-muted-foreground shadow-none",
              !fbNotice && "invisible",
            )}
          />
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={saveFeedback.isPending}
            onClick={() => void handleSaveFeedback()}
          >
            保存反馈
          </Button>
        </div>
      </section>
    </div>
  );
}
