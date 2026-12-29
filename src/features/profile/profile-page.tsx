import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus, Sparkles, UserRound } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { commands } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SpotlightItem } from "@/components/ui/spotlight-card";
import { useReadingPreferences, useReadingTaskStore, useSaveReadingPreferences } from "@/features/reading/ai-api";
import { MarkdownViewer } from "@/features/reading/markdown-viewer";
import { formatReadingDate } from "@/features/reading/reading-helpers";
import { callIpc, toIpcError } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";

export function ProfilePage() {
  const navigate = useNavigate();
  const qc = useQueryClient();
  const stats = useQuery({
    queryKey: queryKeys.reading.profileStats(),
    queryFn: () => callIpc(() => commands.getReaderProfileStats()),
  });
  const insights = useQuery({
    queryKey: queryKeys.reading.readerInsights(),
    queryFn: () => callIpc(() => commands.listReaderInsights()),
  });
  const prefs = useReadingPreferences();
  const savePrefs = useSaveReadingPreferences();
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const runInsight = useMutation({
    mutationFn: () => callIpc(() => commands.startReaderProfileInsight()),
    onSuccess: (task) => {
      useReadingTaskStore.getState().upsertTask(task);
      setNotice("已提交画像建议任务，可在右下角查看进度");
    },
  });

  const handleAcceptInterest = async (name: string) => {
    const p = prefs.data;
    if (!p) {
      return;
    }
    setError(null);
    setNotice(null);
    const merged = Array.from(new Set([...p.interests, name]));
    try {
      await savePrefs.mutateAsync({
        project: p.project,
        goal: p.goal,
        focus: p.focus,
        knowledge: p.knowledge,
        display_name: p.display_name,
        background: p.background,
        interests: merged,
        depth: p.depth,
        max_import_concurrency: p.max_import_concurrency,
        max_analysis_concurrency: p.max_analysis_concurrency,
        request_timeout_secs: p.request_timeout_secs,
        max_article_chars: p.max_article_chars,
        max_images: p.max_images,
        max_chat_input_chars: p.max_chat_input_chars,
        max_chat_output_tokens: p.max_chat_output_tokens,
      });
      void qc.invalidateQueries({ queryKey: queryKeys.reading.preferences() });
      setNotice(`已将「${name}」加入关注主题`);
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const s = stats.data;
  const latestInsight = insights.data?.[0];

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-5xl space-y-6 px-6 py-6">
        <header className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <UserRound className="size-5 text-muted-foreground" />
            <h1 className="text-xl font-semibold tracking-tight">个人画像</h1>
          </div>
          <div className="flex gap-2">
            <Button type="button" variant="outline" size="sm" onClick={() => navigate("/settings")}>
              编辑背景设置
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={runInsight.isPending}
              onClick={() => {
                setError(null);
                setNotice(null);
                void runInsight.mutateAsync().catch((err) => setError(toIpcError(err).message));
              }}
            >
              <Sparkles className="mr-1.5 size-3.5" />
              生成学习建议
            </Button>
          </div>
        </header>

        {error && <p className="text-xs text-destructive">{error}</p>}
        {notice && <p className="text-xs text-muted-foreground">{notice}</p>}

        {s && (
          <section className="grid grid-cols-2 gap-3 sm:grid-cols-4">
            <SpotlightItem className="rounded-lg border bg-card p-3.5">
              <div className="text-xs text-muted-foreground">已保存文章</div>
              <div className="mt-1 text-2xl font-semibold tabular-nums">{s.articles}</div>
            </SpotlightItem>
            <SpotlightItem className="rounded-lg border bg-card p-3.5">
              <div className="text-xs text-muted-foreground">已读与掌握记录</div>
              <div className="mt-1 text-2xl font-semibold tabular-nums">
                {s.read} / {s.mastered_records}
              </div>
            </SpotlightItem>
            <SpotlightItem className="rounded-lg border bg-card p-3.5">
              <div className="text-xs text-muted-foreground">待处理疑问与任务</div>
              <div className="mt-1 text-2xl font-semibold tabular-nums">
                {s.open_questions} / {s.open_actions}
              </div>
            </SpotlightItem>
            <SpotlightItem className="rounded-lg border bg-card p-3.5">
              <div className="text-xs text-muted-foreground">已验证实践任务</div>
              <div className="mt-1 text-2xl font-semibold tabular-nums">
                {s.verified_action_tasks}
              </div>
            </SpotlightItem>
          </section>
        )}

        {s && (
          <section className="grid gap-4 md:grid-cols-2">
            <div className="space-y-2 rounded-lg border bg-card p-4">
              <h2 className="text-xs font-semibold text-muted-foreground">主题分布</h2>
              <div className="flex flex-wrap gap-1.5">
                {s.category_counts.map(([cat, count]) => (
                  <Badge key={cat} variant="secondary" className="gap-1.5 font-normal">
                    <span>{cat}</span>
                    <span className="tabular-nums opacity-70">{count}</span>
                  </Badge>
                ))}
                {s.category_counts.length === 0 && (
                  <span className="text-xs text-muted-foreground">暂无分类统计</span>
                )}
              </div>
            </div>
            <div className="space-y-2 rounded-lg border bg-card p-4">
              <h2 className="text-xs font-semibold text-muted-foreground">高频阅读标签</h2>
              <div className="flex flex-wrap gap-1.5">
                {s.top_tags.map(([tag, count]) => (
                  <Badge key={tag} variant="outline" className="gap-1.5 font-normal">
                    <span>{tag}</span>
                    <span className="tabular-nums opacity-70">{count}</span>
                  </Badge>
                ))}
                {s.top_tags.length === 0 && (
                  <span className="text-xs text-muted-foreground">暂无标签统计</span>
                )}
              </div>
            </div>
          </section>
        )}

        {latestInsight && (
          <section className="space-y-3 rounded-lg border bg-card p-5">
            <div className="flex items-center justify-between gap-2">
              <h2 className="text-sm font-semibold">最新学习建议</h2>
              <span className="text-xs text-muted-foreground">
                {formatReadingDate(latestInsight.created_at)} · {latestInsight.model_name}
              </span>
            </div>
            <MarkdownViewer markdown={latestInsight.markdown} fontSize="sm" />
            {latestInsight.interests.length > 0 && (
              <div className="space-y-2 border-t pt-3">
                <h3 className="text-xs font-medium text-muted-foreground">候选关注主题</h3>
                <div className="grid gap-2 sm:grid-cols-2">
                  {latestInsight.interests.map((item) => (
                    <div
                      key={item.name}
                      className="flex items-start justify-between gap-2 rounded border bg-muted/25 p-2.5 text-xs"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="font-medium">{item.name}</div>
                        <p className="mt-0.5 text-muted-foreground">{item.reason}</p>
                      </div>
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="h-7 shrink-0 px-2 text-xs"
                        onClick={() => void handleAcceptInterest(item.name)}
                      >
                        <Plus className="mr-1 size-3" />
                        加入
                      </Button>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </section>
        )}

        {s && s.recent_notes.length > 0 && (
          <section className="space-y-2 rounded-lg border bg-card p-4">
            <h2 className="text-xs font-semibold text-muted-foreground">近期阅读笔记</h2>
            <div className="divide-y">
              {s.recent_notes.map((n) => (
                <div key={n.id} className="flex items-center justify-between gap-2 py-2 text-xs">
                  <div className="flex min-w-0 items-center gap-2">
                    <Badge variant="outline" className="text-[10px] font-normal">
                      {n.note_kind === "action"
                        ? "实践"
                        : n.note_kind === "question"
                          ? "疑问"
                          : "心得"}
                    </Badge>
                    <span className="truncate font-medium">{n.title}</span>
                  </div>
                  <span className="shrink-0 text-muted-foreground">
                    {formatReadingDate(n.updated_at)}
                  </span>
                </div>
              ))}
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
