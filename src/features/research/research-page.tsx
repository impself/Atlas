import { useState, type FormEvent } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { BookSearch, GitCompare, Search, Sparkles } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { commands, type SourceSearchResult } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { useReadingTaskStore } from "@/features/reading/ai-api";
import { useArticles } from "@/features/reading/api";
import { MarkdownViewer } from "@/features/reading/markdown-viewer";
import { SourceReferenceList } from "@/features/reading/source-reference-list";
import { formatReadingDate } from "@/features/reading/reading-helpers";
import { callIpc, toIpcError } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";
import { cn } from "@/lib/utils";

type Mode = "local" | "research" | "compare";

const COMPARE_SHORTCUTS = [
  "提炼各篇文章的核心方法并对比适用条件",
  "比较各篇文章的论证依据与局限",
  "整理可直接执行的实践核对清单",
  "查找这些文章之间的共识与分歧",
];

export function ResearchPage() {
  const navigate = useNavigate();
  const [mode, setMode] = useState<Mode>("local");
  const [localQuery, setLocalQuery] = useState("");
  const [localResult, setLocalResult] = useState<SourceSearchResult | null>(null);
  const [question, setQuestion] = useState("");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [activeReportId, setActiveReportId] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const articles = useArticles({ sort: "newest" });
  const reports = useQuery({
    queryKey: queryKeys.reading.researchReports(),
    queryFn: () => callIpc(() => commands.listResearchReports()),
  });
  const activeReport = useQuery({
    queryKey: queryKeys.reading.researchDetail(activeReportId),
    queryFn: () => callIpc(() => commands.getResearchReport(activeReportId)),
    enabled: activeReportId !== "",
  });

  const startResearch = useMutation({
    mutationFn: ({ q, ids }: { q: string; ids: string[] }) =>
      callIpc(() => commands.startReadingResearch(q, ids)),
    onSuccess: (task) => {
      useReadingTaskStore.getState().upsertTask(task);
      setNotice("已提交后台分析任务，可在右下角查看进度");
    },
  });

  const handleLocalSearch = async (e: FormEvent) => {
    e.preventDefault();
    if (!localQuery.trim()) {
      return;
    }
    setError(null);
    try {
      const res = await callIpc(() => commands.searchArticlePassages(localQuery.trim()));
      setLocalResult(res);
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const handleRunAi = async () => {
    if (!question.trim() || startResearch.isPending) {
      return;
    }
    if (mode === "compare" && (selectedIds.length < 2 || selectedIds.length > 12)) {
      setError("请选择 2 至 12 篇不同文章进行比较");
      return;
    }
    setError(null);
    setNotice(null);
    try {
      await startResearch.mutateAsync({
        q: question.trim(),
        ids: mode === "compare" ? selectedIds : [],
      });
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const toggleArticle = (id: string) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  };

  return (
    <div className="flex h-full min-h-0 flex-1 overflow-hidden">
      <div className="flex min-w-0 flex-1 flex-col gap-5 overflow-y-auto px-6 py-6">
        <header className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <BookSearch className="size-5 text-muted-foreground" />
            <h1 className="text-xl font-semibold tracking-tight">资料研究</h1>
          </div>
          <div className="flex items-center gap-1 rounded-md border bg-muted/30 p-0.5 text-xs">
            {(
              [
                { id: "local", label: "仅搜原文", icon: Search },
                { id: "research", label: "全馆提问", icon: Sparkles },
                { id: "compare", label: "选文比较", icon: GitCompare },
              ] as const
            ).map(({ id, label, icon: Icon }) => (
              <button
                key={id}
                type="button"
                onClick={() => {
                  setMode(id);
                  setError(null);
                  setNotice(null);
                }}
                className={cn(
                  "flex items-center gap-1.5 rounded px-2.5 py-1 transition-colors",
                  mode === id
                    ? "bg-background font-medium text-foreground shadow-xs"
                    : "text-muted-foreground hover:text-foreground",
                )}
              >
                <Icon className="size-3.5" />
                <span>{label}</span>
              </button>
            ))}
          </div>
        </header>

        {error && <p className="text-xs text-destructive">{error}</p>}
        {notice && <p className="text-xs text-muted-foreground">{notice}</p>}

        {mode === "local" ? (
          <section className="space-y-4">
            <form onSubmit={(e) => void handleLocalSearch(e)} className="flex gap-2">
              <Input
                value={localQuery}
                onChange={(e) => setLocalQuery(e.target.value)}
                placeholder="输入关键词离线查找原文片段"
                className="flex-1"
              />
              <Button type="submit">查找</Button>
            </form>
            {localResult && (
              <div className="space-y-2.5">
                <p className="text-xs text-muted-foreground">
                  共命中 {localResult.total} 处，当前展示 {localResult.hits.length} 处
                </p>
                {localResult.hits.map((hit, idx) => (
                  <button
                    key={`${hit.article_id}-${hit.block_id}-${idx}`}
                    type="button"
                    onClick={() => navigate(`/reading/${hit.article_id}`)}
                    className="w-full rounded-lg border bg-card p-3 text-left transition-colors hover:border-ring"
                  >
                    <div className="flex items-center gap-2 text-xs font-medium">
                      <span>{hit.title}</span>
                      <Badge variant="outline" className="text-[10px] font-normal">
                        {hit.block_id}
                      </Badge>
                    </div>
                    <p className="mt-1.5 line-clamp-3 text-xs text-muted-foreground">{hit.text}</p>
                  </button>
                ))}
              </div>
            )}
          </section>
        ) : (
          <section className="space-y-3">
            <Textarea
              value={question}
              onChange={(e) => setQuestion(e.target.value)}
              rows={3}
              placeholder={
                mode === "compare"
                  ? "填写要比较的问题或点击下方快捷方式"
                  : "输入自然语言问题，自动扩展检索词并依据原文作答"
              }
            />
            {mode === "compare" && (
              <>
                <div className="flex flex-wrap gap-1.5">
                  {COMPARE_SHORTCUTS.map((tpl) => (
                    <button
                      key={tpl}
                      type="button"
                      onClick={() => setQuestion(tpl)}
                      className="rounded-md border px-2 py-1 text-xs text-muted-foreground hover:bg-muted hover:text-foreground"
                    >
                      {tpl}
                    </button>
                  ))}
                </div>
                <div className="space-y-1.5 rounded-lg border bg-card p-3">
                  <div className="text-xs font-medium text-muted-foreground">
                    已选择 {selectedIds.length} 篇文章
                  </div>
                  <div className="grid max-h-52 gap-1.5 overflow-y-auto sm:grid-cols-2">
                    {(articles.data ?? []).map((art) => (
                      <label
                        key={art.id}
                        className="flex cursor-pointer items-center gap-2 rounded border px-2.5 py-1.5 text-xs hover:bg-muted/40"
                      >
                        <input
                          type="checkbox"
                          checked={selectedIds.includes(art.id)}
                          onChange={() => toggleArticle(art.id)}
                          className="accent-primary"
                        />
                        <span className="truncate">{art.title}</span>
                      </label>
                    ))}
                  </div>
                </div>
              </>
            )}
            <div className="flex justify-end">
              <Button
                type="button"
                disabled={!question.trim() || startResearch.isPending}
                onClick={() => void handleRunAi()}
              >
                <Sparkles className="mr-1.5 size-4" />
                {mode === "compare" ? "开始比较" : "开始研究"}
              </Button>
            </div>
          </section>
        )}

        {activeReport.data && (
          <section className="space-y-3 rounded-lg border bg-card p-5">
            <div className="flex flex-wrap items-center gap-2">
              <Badge>{activeReport.data.kind === "compare" ? "多篇比较" : "全馆研究"}</Badge>
              <span className="text-sm font-semibold">{activeReport.data.question}</span>
            </div>
            <div className="flex flex-wrap gap-3 text-xs text-muted-foreground">
              <span>命中 {activeReport.data.total_matches} 处</span>
              <span>采用 {activeReport.data.source_count} 段</span>
              <span>{activeReport.data.model_name}</span>
              <span>{formatReadingDate(activeReport.data.created_at)}</span>
            </div>
            <MarkdownViewer markdown={activeReport.data.markdown} fontSize="sm" />
            <SourceReferenceList references={activeReport.data.references} />
          </section>
        )}
      </div>

      <aside className="hidden w-72 shrink-0 flex-col border-l bg-muted/15 p-4 lg:flex">
        <h2 className="mb-3 text-xs font-semibold text-muted-foreground">研究历史</h2>
        <div className="min-h-0 flex-1 space-y-2 overflow-y-auto">
          {(reports.data ?? []).map((item) => (
            <button
              key={item.id}
              type="button"
              onClick={() => setActiveReportId(item.id)}
              className={cn(
                "w-full rounded-md border bg-card p-2.5 text-left text-xs transition-colors hover:border-ring",
                activeReportId === item.id && "border-primary bg-accent/50",
              )}
            >
              <div className="flex items-center gap-1.5">
                <Badge variant="outline" className="text-[10px] font-normal">
                  {item.kind === "compare" ? "比较" : "研究"}
                </Badge>
                <span className="text-[10px] text-muted-foreground">
                  {formatReadingDate(item.created_at)}
                </span>
              </div>
              <p className="mt-1 line-clamp-2 font-medium">{item.question}</p>
            </button>
          ))}
          {(reports.data ?? []).length === 0 && (
            <p className="py-8 text-center text-xs text-muted-foreground">暂无历史记录</p>
          )}
        </div>
      </aside>
    </div>
  );
}
