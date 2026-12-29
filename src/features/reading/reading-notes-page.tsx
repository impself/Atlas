import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, Copy, FlaskConical, NotebookPen, Plus, Star } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { commands, type ReadingNoteItem, type ReadingNoteKind } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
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
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { PracticeRunsDialog } from "@/features/practice/practice-runs-panel";
import { formatReadingDate } from "@/features/reading/reading-helpers";
import { callIpc, toIpcError } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";
import { cn } from "@/lib/utils";

const KIND_LABELS: Record<ReadingNoteKind, string> = {
  note: "心得",
  question: "疑问",
  action: "实践任务",
};

const ALL = "all";

export function ReadingNotesPage() {
  const navigate = useNavigate();
  const qc = useQueryClient();

  const [kindFilter, setKindFilter] = useState<ReadingNoteKind | typeof ALL>(ALL);
  const [queryText, setQueryText] = useState("");
  const [favoriteOnly, setFavoriteOnly] = useState(false);
  const [page, setPage] = useState(1);

  const [dialogOpen, setDialogOpen] = useState(false);
  const [editing, setEditing] = useState<ReadingNoteItem | null>(null);
  const [title, setTitle] = useState("");
  const [contentMd, setContentMd] = useState("");
  const [kind, setKind] = useState<ReadingNoteKind>("note");
  const [tagsText, setTagsText] = useState("");
  const [isFavorite, setIsFavorite] = useState(false);
  const [completed, setCompleted] = useState(false);
  const [practiceTarget, setPracticeTarget] = useState<{ id: string; title: string } | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const filter = {
    query: queryText.trim() || null,
    kind: kindFilter === ALL ? null : kindFilter,
    favorite_only: favoriteOnly ? true : null,
    page,
  };
  const notes = useQuery({
    queryKey: queryKeys.reading.notes(filter),
    queryFn: () => callIpc(() => commands.listReadingNotes(filter)),
  });

  const invalidate = () => {
    void qc.invalidateQueries({ queryKey: ["reading", "notes"] });
    void qc.invalidateQueries({ queryKey: queryKeys.reading.profileStats() });
  };

  const save = useMutation({
    mutationFn: () => {
      const tags = tagsText
        .split(/[,，]/)
        .map((s) => s.trim())
        .filter(Boolean);
      if (editing) {
        return callIpc(() =>
          commands.updateReadingNote({
            id: editing.id,
            expected_revision: editing.revision,
            title,
            content_md: contentMd,
            note_kind: kind,
            tags,
            is_favorite: isFavorite,
            completed: kind === "note" ? false : completed,
          }),
        );
      }
      return callIpc(() =>
        commands.createReadingNote({
          title,
          content_md: contentMd,
          note_kind: kind,
          tags,
          source_article_id: null,
          source_block_id: null,
          source_excerpt: null,
          source_turn_id: null,
        }),
      );
    },
    onSuccess: () => {
      setDialogOpen(false);
      invalidate();
    },
  });

  const openCreate = () => {
    setEditing(null);
    setTitle("");
    setContentMd("");
    setKind("note");
    setTagsText("");
    setIsFavorite(false);
    setCompleted(false);
    setError(null);
    setDialogOpen(true);
  };

  const openEdit = (item: ReadingNoteItem) => {
    setEditing(item);
    setTitle(item.title);
    setContentMd(item.content_md);
    setKind(item.note_kind);
    setTagsText(item.tags.join(", "));
    setIsFavorite(item.is_favorite);
    setCompleted(item.completed);
    setError(null);
    setDialogOpen(true);
  };

  const handleCopyMarkdown = async (item: ReadingNoteItem) => {
    const lines = [
      `# ${item.title}`,
      "",
      `- 类型：${KIND_LABELS[item.note_kind]}`,
      item.source_title ? `- 来源：${item.source_title} (${item.source_url})` : "",
      item.note_kind !== "note" ? `- 状态：${item.completed ? "已完成" : "未完成"}` : "",
      item.source_excerpt ? `\n> ${item.source_excerpt}\n` : "",
      item.content_md,
    ]
      .filter((line) => line !== "")
      .join("\n");
    await navigator.clipboard.writeText(lines);
    setCopiedId(item.id);
    setTimeout(() => setCopiedId(null), 1500);
  };

  const rows = notes.data?.items ?? [];

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-5xl space-y-5 px-6 py-6">
        <header className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <NotebookPen className="size-5 text-muted-foreground" />
            <h1 className="text-xl font-semibold tracking-tight">阅读笔记</h1>
          </div>
          <Button type="button" size="sm" onClick={openCreate}>
            <Plus className="mr-1.5 size-4" />
            新建笔记
          </Button>
        </header>

        <div className="flex flex-wrap items-center gap-2">
          <Input
            value={queryText}
            onChange={(e) => {
              setQueryText(e.target.value);
              setPage(1);
            }}
            placeholder="搜索标题、正文或摘录"
            className="min-w-52 flex-1"
          />
          <Select
            value={kindFilter}
            onValueChange={(v) => {
              setKindFilter(v as ReadingNoteKind | typeof ALL);
              setPage(1);
            }}
          >
            <SelectTrigger className="w-32">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL}>全部类型</SelectItem>
              <SelectItem value="note">心得</SelectItem>
              <SelectItem value="question">疑问</SelectItem>
              <SelectItem value="action">实践任务</SelectItem>
            </SelectContent>
          </Select>
          <Button
            type="button"
            size="sm"
            variant={favoriteOnly ? "default" : "outline"}
            onClick={() => setFavoriteOnly((v) => !v)}
          >
            <Star className={cn("mr-1 size-3.5", favoriteOnly && "fill-current")} />
            只看置顶
          </Button>
        </div>

        <div className="grid gap-2.5">
          {rows.map((item) => (
            <div key={item.id} className="rounded-lg border bg-card p-4 text-xs">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <button
                  type="button"
                  onClick={() => openEdit(item)}
                  className="min-w-0 flex-1 text-left"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-sm font-semibold">{item.title}</span>
                    <Badge variant="secondary">{KIND_LABELS[item.note_kind]}</Badge>
                    {item.is_favorite && <Badge variant="outline">置顶</Badge>}
                    {item.note_kind !== "note" && (
                      <Badge variant={item.completed ? "default" : "outline"}>
                        {item.completed ? "已完成" : "待处理"}
                      </Badge>
                    )}
                    {item.verified_practice_count > 0 && (
                      <Badge variant="default">已验证 {item.verified_practice_count}</Badge>
                    )}
                  </div>
                  {item.source_title &&
                    (item.source_article_id ? (
                      <p
                        className="mt-1 cursor-pointer text-muted-foreground hover:underline"
                        onClick={(e) => {
                          e.stopPropagation();
                          navigate(`/reading/${item.source_article_id}`);
                        }}
                      >
                        来源：{item.source_title}
                      </p>
                    ) : (
                      <p className="mt-1 text-muted-foreground">
                        来源：{item.source_title} · 原文已删除
                      </p>
                    ))}
                  {item.source_excerpt && (
                    <blockquote className="mt-2 line-clamp-2 border-l-2 border-primary/40 pl-2 text-muted-foreground">
                      {item.source_excerpt}
                    </blockquote>
                  )}
                </button>

                <div className="flex shrink-0 items-center gap-1">
                  {item.note_kind === "action" && (
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      className="h-7 px-2 text-xs"
                      onClick={() => setPracticeTarget({ id: item.id, title: item.title })}
                    >
                      <FlaskConical className="mr-1 size-3" />
                      实践 {item.practice_count}
                    </Button>
                  )}
                  <Button
                    type="button"
                    size="icon-sm"
                    variant="ghost"
                    aria-label="复制导出"
                    onClick={() => void handleCopyMarkdown(item)}
                  >
                    {copiedId === item.id ? (
                      <Check className="size-3.5 text-emerald-600" />
                    ) : (
                      <Copy className="size-3.5" />
                    )}
                  </Button>
                </div>
              </div>
              <div className="mt-2 flex flex-wrap items-center gap-2 text-[11px] text-muted-foreground">
                <span>{formatReadingDate(item.updated_at)}</span>
                {item.tags.map((t) => (
                  <Badge key={t} variant="outline" className="text-[10px] font-normal">
                    {t}
                  </Badge>
                ))}
              </div>
            </div>
          ))}
          {rows.length === 0 && (
            <div className="rounded-lg border border-dashed py-16 text-center text-xs text-muted-foreground">
              暂无匹配的阅读笔记
            </div>
          )}
        </div>

        {(notes.data?.total ?? 0) > (notes.data?.page_size ?? 40) && (
          <div className="flex items-center justify-end gap-2 text-xs">
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={page <= 1}
              onClick={() => setPage((p) => Math.max(1, p - 1))}
            >
              上一页
            </Button>
            <span>第 {page} 页</span>
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={() => setPage((p) => p + 1)}
            >
              下一页
            </Button>
          </div>
        )}
      </div>

      <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
        <DialogContent className="max-w-xl">
          <DialogHeader>
            <DialogTitle className="text-base">{editing ? "编辑阅读笔记" : "新建阅读笔记"}</DialogTitle>
          </DialogHeader>
          <div className="space-y-3 text-xs">
            <div className="grid gap-2 sm:grid-cols-[1fr_140px]">
              <div className="space-y-1">
                <Label className="text-xs">标题</Label>
                <Input value={title} onChange={(e) => setTitle(e.target.value)} />
              </div>
              <div className="space-y-1">
                <Label className="text-xs">类型</Label>
                <Select value={kind} onValueChange={(v) => setKind(v as ReadingNoteKind)}>
                  <SelectTrigger className="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="note">心得</SelectItem>
                    <SelectItem value="question">疑问</SelectItem>
                    <SelectItem value="action">实践任务</SelectItem>
                  </SelectContent>
                </Select>
              </div>
            </div>
            <div className="space-y-1">
              <Label className="text-xs">正文</Label>
              <Textarea rows={6} value={contentMd} onChange={(e) => setContentMd(e.target.value)} />
            </div>
            <div className="space-y-1">
              <Label className="text-xs">标签</Label>
              <Input
                value={tagsText}
                onChange={(e) => setTagsText(e.target.value)}
                placeholder="用逗号分隔"
              />
            </div>
            {editing && (
              <div className="flex flex-wrap gap-4 pt-1">
                <label className="flex cursor-pointer items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={isFavorite}
                    onChange={(e) => setIsFavorite(e.target.checked)}
                    className="accent-primary"
                  />
                  <span>置顶</span>
                </label>
                {kind !== "note" && (
                  <label className="flex cursor-pointer items-center gap-1.5">
                    <input
                      type="checkbox"
                      checked={completed}
                      onChange={(e) => setCompleted(e.target.checked)}
                      className="accent-primary"
                    />
                    <span>标记完成</span>
                  </label>
                )}
              </div>
            )}
            {error && <p className="text-destructive">{error}</p>}
          </div>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={() => setDialogOpen(false)}>
              取消
            </Button>
            <Button
              type="button"
              disabled={!title.trim() || save.isPending}
              onClick={() => {
                setError(null);
                void save.mutateAsync().catch((err) => setError(toIpcError(err).message));
              }}
            >
              保存
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <PracticeRunsDialog
        noteId={practiceTarget?.id ?? null}
        noteTitle={practiceTarget?.title ?? ""}
        onOpenChange={(open) => {
          if (!open) {
            setPracticeTarget(null);
          }
        }}
      />
    </div>
  );
}
