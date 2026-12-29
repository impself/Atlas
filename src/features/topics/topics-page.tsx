import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive, FolderKanban, FolderPlus, Plus, RotateCcw, Sparkles, Trash2 } from "lucide-react";
import { useNavigate, useParams } from "react-router-dom";
import { commands } from "@/bindings";
import { Badge } from "@/components/ui/badge";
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
import { Textarea } from "@/components/ui/textarea";
import { useProjects } from "@/features/projects/api";
import { useReadingTaskStore } from "@/features/reading/ai-api";
import { useArticles } from "@/features/reading/api";
import { MarkdownViewer } from "@/features/reading/markdown-viewer";
import { SourceReferenceList } from "@/features/reading/source-reference-list";
import { formatReadingDate } from "@/features/reading/reading-helpers";
import { callIpc, toIpcError } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";
import { cn } from "@/lib/utils";

export function TopicsPage() {
  const { topicId = "" } = useParams();
  const navigate = useNavigate();
  const qc = useQueryClient();

  const [includeArchived, setIncludeArchived] = useState(false);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [editId, setEditId] = useState<string | null>(null);
  const [title, setTitle] = useState("");
  const [goal, setGoal] = useState("");
  const [desc, setDesc] = useState("");
  const [qaQuestion, setQaQuestion] = useState("");
  const [deleteId, setDeleteId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const topics = useQuery({
    queryKey: queryKeys.reading.topics(includeArchived),
    queryFn: () => callIpc(() => commands.listReadingTopics(includeArchived)),
  });
  const detail = useQuery({
    queryKey: queryKeys.reading.topicDetail(topicId),
    queryFn: () => callIpc(() => commands.getReadingTopic(topicId)),
    enabled: topicId !== "",
  });
  const reports = useQuery({
    queryKey: queryKeys.reading.topicReports(topicId),
    queryFn: () => callIpc(() => commands.listTopicReports(topicId)),
    enabled: topicId !== "",
  });
  const allArticles = useArticles({ sort: "newest" });
  const allProjects = useProjects();
  const linkedProjects = useQuery({
    queryKey: ["reading", "links", "topic-projects", topicId],
    queryFn: () =>
      callIpc(() => commands.listReadingLinksByTarget("topic", topicId, "project")),
    enabled: topicId !== "",
  });
  const allNotes = useQuery({
    queryKey: queryKeys.reading.notes({ page: 1 }),
    queryFn: () => callIpc(() => commands.listReadingNotes({ page: 1 })),
  });

  const invalidate = () => {
    void qc.invalidateQueries({ queryKey: ["reading", "topics"] });
    if (topicId) {
      void qc.invalidateQueries({ queryKey: queryKeys.reading.topicDetail(topicId) });
      void qc.invalidateQueries({ queryKey: queryKeys.reading.topicReports(topicId) });
    }
  };

  const saveTopic = useMutation({
    mutationFn: () =>
      callIpc(() =>
        commands.saveReadingTopic({
          id: editId,
          title,
          goal,
          description: desc,
          archived: null,
          article_ids: null,
        }),
      ),
    onSuccess: (res) => {
      setDialogOpen(false);
      invalidate();
      navigate(`/topics/${res.topic.id}`);
    },
  });

  const toggleArchive = useMutation({
    mutationFn: ({ id, archived }: { id: string; archived: boolean }) => {
      const target = detail.data?.topic;
      return callIpc(() =>
        commands.saveReadingTopic({
          id,
          title: target?.title ?? "",
          goal: target?.goal ?? "",
          description: target?.description ?? "",
          archived,
          article_ids: null,
        }),
      );
    },
    onSuccess: invalidate,
  });

  const deleteTopic = useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deleteReadingTopic(id)),
    onSuccess: () => {
      setDeleteId(null);
      invalidate();
      navigate("/topics");
    },
  });

  const addArticle = useMutation({
    mutationFn: (articleId: string) =>
      callIpc(() => commands.addArticleToTopic(topicId, articleId)),
    onSuccess: invalidate,
  });
  const removeArticle = useMutation({
    mutationFn: (articleId: string) =>
      callIpc(() => commands.removeArticleFromTopic(topicId, articleId)),
    onSuccess: invalidate,
  });
  const addNote = useMutation({
    mutationFn: (noteId: string) => callIpc(() => commands.addNoteToTopic(topicId, noteId)),
    onSuccess: invalidate,
  });
  const removeNote = useMutation({
    mutationFn: (noteId: string) =>
      callIpc(() => commands.removeNoteFromTopic(topicId, noteId)),
    onSuccess: invalidate,
  });
  const linkProject = useMutation({
    mutationFn: (projectId: string) =>
      callIpc(() =>
        commands.linkReadingEntity("project", projectId, "topic", topicId, "references_topic"),
      ),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["reading", "links"] });
    },
    onError: (err) => setError(toIpcError(err).message),
  });
  const unlinkProject = useMutation({
    mutationFn: (projectId: string) =>
      callIpc(() =>
        commands.unlinkReadingEntity("project", projectId, "topic", topicId, "references_topic"),
      ),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["reading", "links"] });
    },
    onError: (err) => setError(toIpcError(err).message),
  });

  const startQa = useMutation({
    mutationFn: (q: string) => callIpc(() => commands.startTopicQa(topicId, q)),
    onSuccess: (task) => {
      useReadingTaskStore.getState().upsertTask(task);
      setQaQuestion("");
      setNotice("已提交专题问答任务，可在右下角查看进度");
    },
  });

  const startNovelty = useMutation({
    mutationFn: (articleId: string) =>
      callIpc(() => commands.startArticleNovelty(topicId, articleId)),
    onSuccess: (task) => {
      useReadingTaskStore.getState().upsertTask(task);
      setNotice("已提交新增阅读价值任务，可在右下角查看进度");
    },
  });

  const openCreate = () => {
    setEditId(null);
    setTitle("");
    setGoal("");
    setDesc("");
    setError(null);
    setDialogOpen(true);
  };

  const openEdit = () => {
    const t = detail.data?.topic;
    if (!t) {
      return;
    }
    setEditId(t.id);
    setTitle(t.title);
    setGoal(t.goal);
    setDesc(t.description);
    setError(null);
    setDialogOpen(true);
  };

  const active = detail.data;
  const articleMap = new Map((allArticles.data ?? []).map((a) => [a.id, a]));
  const noteMap = new Map((allNotes.data?.items ?? []).map((n) => [n.id, n]));

  return (
    <div className="flex h-full min-h-0 flex-1 overflow-hidden">
      <aside className="flex w-72 shrink-0 flex-col border-r bg-muted/15 p-3">
        <div className="mb-3 flex items-center justify-between gap-2">
          <h1 className="text-sm font-semibold">学习专题</h1>
          <Button type="button" size="sm" variant="outline" onClick={openCreate}>
            <Plus className="mr-1 size-3.5" />
            新建
          </Button>
        </div>
        <label className="mb-2 flex cursor-pointer items-center gap-1.5 text-xs text-muted-foreground">
          <input
            type="checkbox"
            checked={includeArchived}
            onChange={(e) => setIncludeArchived(e.target.checked)}
            className="accent-primary"
          />
          <span>显示已归档</span>
        </label>
        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto">
          {(topics.data ?? []).map((item) => (
            <button
              key={item.id}
              type="button"
              onClick={() => navigate(`/topics/${item.id}`)}
              className={cn(
                "w-full rounded-md border bg-card p-2.5 text-left text-xs transition-colors hover:border-ring",
                topicId === item.id && "border-primary bg-accent/50",
              )}
            >
              <div className="flex items-center justify-between gap-1">
                <span className="truncate font-medium">{item.title}</span>
                {item.archived && <Badge variant="outline">已归档</Badge>}
              </div>
              <p className="mt-1 line-clamp-1 text-muted-foreground">{item.goal || "未设置目标"}</p>
              <div className="mt-1.5 flex gap-2 text-[11px] text-muted-foreground">
                <span>{item.article_count} 篇</span>
                <span>{item.note_count} 笔记</span>
                <span>{item.report_count} 报告</span>
              </div>
            </button>
          ))}
          {(topics.data ?? []).length === 0 && (
            <div className="py-10 text-center text-xs text-muted-foreground">
              <FolderPlus className="mx-auto mb-2 size-6 opacity-50" />
              暂无学习专题
            </div>
          )}
        </div>
      </aside>

      <div className="min-w-0 flex-1 overflow-y-auto px-6 py-6">
        {error && <p className="mb-3 text-xs text-destructive">{error}</p>}
        {notice && <p className="mb-3 text-xs text-muted-foreground">{notice}</p>}

        {!active ? (
          <div className="flex h-full items-center justify-center text-sm text-muted-foreground">
            选择左侧专题或新建一个专题开始组织资料
          </div>
        ) : (
          <div className="mx-auto max-w-4xl space-y-6">
            <header className="flex flex-wrap items-start justify-between gap-3 border-b pb-4">
              <div className="space-y-1">
                <h2 className="text-xl font-semibold tracking-tight">{active.topic.title}</h2>
                {active.topic.goal && <p className="text-sm text-muted-foreground">{active.topic.goal}</p>}
                {active.topic.description && (
                  <p className="text-xs text-muted-foreground">{active.topic.description}</p>
                )}
              </div>
              <div className="flex items-center gap-1.5">
                <Button type="button" size="sm" variant="outline" onClick={openEdit}>
                  编辑
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() =>
                    void toggleArchive.mutateAsync({
                      id: active.topic.id,
                      archived: !active.topic.archived,
                    })
                  }
                >
                  {active.topic.archived ? (
                    <RotateCcw className="mr-1 size-3.5" />
                  ) : (
                    <Archive className="mr-1 size-3.5" />
                  )}
                  {active.topic.archived ? "恢复" : "归档"}
                </Button>
                <Button
                  type="button"
                  size="icon-sm"
                  variant="ghost"
                  aria-label="删除专题"
                  onClick={() => setDeleteId(active.topic.id)}
                >
                  <Trash2 className="size-4 text-muted-foreground hover:text-destructive" />
                </Button>
              </div>
            </header>

            <section className="grid gap-4 md:grid-cols-2">
              <div className="space-y-2 rounded-lg border bg-card p-4">
                <h3 className="text-xs font-semibold text-muted-foreground">关联文章</h3>
                <div className="space-y-1.5">
                  {active.article_ids.map((aid) => {
                    const art = articleMap.get(aid);
                    return (
                      <div key={aid} className="flex items-center justify-between gap-2 rounded border px-2.5 py-1.5 text-xs">
                        <button
                          type="button"
                          onClick={() => navigate(`/reading/${aid}`)}
                          className="min-w-0 flex-1 truncate text-left hover:underline"
                        >
                          {art?.title ?? aid}
                        </button>
                        <Button
                          type="button"
                          size="sm"
                          variant="ghost"
                          className="h-6 px-1.5 text-[11px]"
                          onClick={() => {
                            setError(null);
                            void startNovelty
                              .mutateAsync(aid)
                              .catch((err) => setError(toIpcError(err).message));
                          }}
                        >
                          评估价值
                        </Button>
                        <button
                          type="button"
                          aria-label="移除文章"
                          onClick={() => void removeArticle.mutateAsync(aid)}
                        >
                          <Trash2 className="size-3.5 text-muted-foreground hover:text-destructive" />
                        </button>
                      </div>
                    );
                  })}
                </div>
                <div className="max-h-32 space-y-1 overflow-y-auto border-t pt-2">
                  {(allArticles.data ?? [])
                    .filter((a) => !active.article_ids.includes(a.id))
                    .map((a) => (
                      <button
                        key={a.id}
                        type="button"
                        onClick={() => void addArticle.mutateAsync(a.id)}
                        className="flex w-full items-center gap-1.5 rounded px-2 py-1 text-left text-xs text-muted-foreground hover:bg-muted hover:text-foreground"
                      >
                        <Plus className="size-3" />
                        <span className="truncate">{a.title}</span>
                      </button>
                    ))}
                </div>
              </div>

              <div className="space-y-2 rounded-lg border bg-card p-4">
                <h3 className="text-xs font-semibold text-muted-foreground">关联阅读笔记</h3>
                <div className="space-y-1.5">
                  {active.note_ids.map((nid) => {
                    const n = noteMap.get(nid);
                    return (
                      <div key={nid} className="flex items-center justify-between gap-2 rounded border px-2.5 py-1.5 text-xs">
                        <span className="truncate">{n?.title ?? nid}</span>
                        <button
                          type="button"
                          aria-label="移除笔记"
                          onClick={() => void removeNote.mutateAsync(nid)}
                        >
                          <Trash2 className="size-3.5 text-muted-foreground hover:text-destructive" />
                        </button>
                      </div>
                    );
                  })}
                </div>
                <div className="max-h-32 space-y-1 overflow-y-auto border-t pt-2">
                  {(allNotes.data?.items ?? [])
                    .filter((n) => !active.note_ids.includes(n.id))
                    .map((n) => (
                      <button
                        key={n.id}
                        type="button"
                        onClick={() => void addNote.mutateAsync(n.id)}
                        className="flex w-full items-center gap-1.5 rounded px-2 py-1 text-left text-xs text-muted-foreground hover:bg-muted hover:text-foreground"
                      >
                        <Plus className="size-3" />
                        <span className="truncate">{n.title}</span>
                      </button>
                    ))}
                </div>
              </div>
            </section>

            <section className="space-y-2 rounded-lg border bg-card p-4 text-xs">
              <div className="flex items-center gap-1.5 font-semibold text-muted-foreground">
                <FolderKanban className="size-3.5" />
                关联项目
              </div>
              <div className="flex flex-wrap gap-1.5">
                {(linkedProjects.data ?? []).map((item) => (
                  <Badge key={item.source_id} variant="secondary" className="gap-1 font-normal">
                    <button
                      type="button"
                      onClick={() => navigate(`/projects/${item.source_id}`)}
                      className="max-w-48 truncate hover:underline"
                    >
                      {item.title}
                    </button>
                    <button
                      type="button"
                      aria-label="解除项目关联"
                      onClick={() => void unlinkProject.mutateAsync(item.source_id)}
                    >
                      <Trash2 className="size-3 text-muted-foreground hover:text-destructive" />
                    </button>
                  </Badge>
                ))}
                {(linkedProjects.data ?? []).length === 0 && (
                  <span className="text-muted-foreground">暂未关联项目</span>
                )}
              </div>
              <div className="flex flex-wrap gap-1 pt-1">
                {(allProjects.data ?? [])
                  .filter(
                    (p) => !(linkedProjects.data ?? []).some((lp) => lp.source_id === p.id),
                  )
                  .slice(0, 8)
                  .map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => void linkProject.mutateAsync(p.id)}
                      className="flex max-w-48 items-center gap-0.5 rounded border px-1.5 py-0.5 text-[11px] text-muted-foreground hover:bg-muted hover:text-foreground"
                    >
                      <Plus className="size-2.5 shrink-0" />
                      <span className="truncate">{p.name}</span>
                    </button>
                  ))}
              </div>
            </section>

            <section className="space-y-2.5 rounded-lg border bg-card p-4">
              <h3 className="text-xs font-semibold text-muted-foreground">专题问答</h3>
              <Textarea
                rows={2}
                value={qaQuestion}
                onChange={(e) => setQaQuestion(e.target.value)}
                placeholder="围绕当前专题目标提问，仅使用专题内关联的文章与笔记"
              />
              <div className="flex justify-end">
                <Button
                  type="button"
                  size="sm"
                  disabled={!qaQuestion.trim() || startQa.isPending}
                  onClick={() => {
                    setError(null);
                    void startQa
                      .mutateAsync(qaQuestion.trim())
                      .catch((err) => setError(toIpcError(err).message));
                  }}
                >
                  <Sparkles className="mr-1.5 size-3.5" />
                  发起专题问答
                </Button>
              </div>
            </section>

            <section className="space-y-3">
              <h3 className="text-xs font-semibold text-muted-foreground">历史分析与问答</h3>
              {(reports.data ?? []).map((rep) => (
                <div key={rep.id} className="space-y-2 rounded-lg border bg-card p-4 text-xs">
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge variant="secondary">{rep.kind === "qa" ? "专题问答" : "新增价值"}</Badge>
                    <span className="text-muted-foreground">{formatReadingDate(rep.created_at)}</span>
                    <span className="text-muted-foreground">{rep.model_name}</span>
                  </div>
                  {rep.question && <p className="font-medium">{rep.question}</p>}
                  <MarkdownViewer markdown={rep.markdown} fontSize="sm" />
                  <SourceReferenceList references={rep.references} />
                  {rep.findings.length > 0 && (
                    <div className="space-y-1.5 border-t pt-2">
                      {rep.findings.map((f, i) => (
                        <div key={i} className="rounded bg-muted/40 p-2">
                          <div className="flex items-center gap-1.5 font-medium">
                            <Badge variant="outline" className="text-[10px]">{f.kind}</Badge>
                            <span>{f.title}</span>
                          </div>
                          <p className="mt-1 text-muted-foreground">{f.explanation}</p>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              ))}
            </section>
          </div>
        )}
      </div>

      <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle className="text-base">{editId ? "编辑专题" : "新建学习专题"}</DialogTitle>
          </DialogHeader>
          <div className="space-y-3 text-xs">
            <div className="space-y-1">
              <Label className="text-xs">名称</Label>
              <Input value={title} onChange={(e) => setTitle(e.target.value)} />
            </div>
            <div className="space-y-1">
              <Label className="text-xs">学习目标</Label>
              <Textarea rows={2} value={goal} onChange={(e) => setGoal(e.target.value)} />
            </div>
            <div className="space-y-1">
              <Label className="text-xs">补充说明</Label>
              <Textarea rows={2} value={desc} onChange={(e) => setDesc(e.target.value)} />
            </div>
            {error && <p className="text-destructive">{error}</p>}
          </div>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={() => setDialogOpen(false)}>
              取消
            </Button>
            <Button
              type="button"
              disabled={!title.trim() || saveTopic.isPending}
              onClick={() => {
                setError(null);
                void saveTopic.mutateAsync().catch((err) => setError(toIpcError(err).message));
              }}
            >
              保存
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={deleteId !== null}
        onOpenChange={(next) => {
          if (!next) {
            setDeleteId(null);
          }
        }}
        title="删除学习专题"
        description="会清除专题设置、关联关系与专题分析历史，原有的文章、笔记和实践记录均会保留。"
        confirmLabel="确认删除"
        destructive
        pending={deleteTopic.isPending}
        onConfirm={async () => {
          if (deleteId) {
            await deleteTopic.mutateAsync(deleteId);
          }
        }}
      />
    </div>
  );
}
