import { useCallback, useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowLeft,
  Check,
  Copy,
  ExternalLink,
  Maximize2,
  Minimize2,
  NotebookPen,
  PanelRight,
  Star,
  Trash2,
} from "lucide-react";
import { useLocation, useNavigate, useParams } from "react-router-dom";
import {
  commands,
  type EvidenceItem,
  type ReadingNoteKind,
  type ReadingStatus,
  type SourceReference,
} from "@/bindings";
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
import { Textarea } from "@/components/ui/textarea";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { callIpc, toIpcError } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";
import { cn } from "@/lib/utils";
import {
  useArticleDetail,
  useSetArticleFavorite,
  useSetArticleReadingStatus,
} from "./api";
import { ArticleChatPanel, type ActiveSelection } from "@/features/assistant/article-chat-panel";
import { AnalysisPanel } from "./analysis-panel";
import { DeleteArticleDialog } from "./delete-article-dialog";
import { MarkdownViewer, type HighlightAnchor } from "./markdown-viewer";
import {
  formatReadingDate,
  loadReadingFontSize,
  READING_STATUS_OPTIONS,
  saveReadingFontSize,
  type ReadingFontSize,
} from "./reading-helpers";

export function ArticleReaderPage() {
  const { articleId = "" } = useParams();
  const navigate = useNavigate();
  const location = useLocation();
  const qc = useQueryClient();

  const detail = useArticleDetail(articleId);
  const setFavorite = useSetArticleFavorite();
  const setStatus = useSetArticleReadingStatus();

  const [fontSize, setFontSize] = useState<ReadingFontSize>(() => loadReadingFontSize());
  const [focusMode, setFocusMode] = useState(false);
  const [panelOpen, setPanelOpen] = useState(true);
  const [panelTab, setPanelTab] = useState<"analysis" | "chat">("analysis");
  const [chatSelection, setChatSelection] = useState<ActiveSelection | null>(null);
  const [highlight, setHighlight] = useState<HighlightAnchor | null>(null);
  // true 表示当前高亮来自「原文依据」跳转（而非页内分析栏），决定「返回报告」的行为
  const [highlightFromLink, setHighlightFromLink] = useState(false);
  const [highlightNotice, setHighlightNotice] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [noteOpen, setNoteOpen] = useState(false);
  const [noteTitle, setNoteTitle] = useState("");
  const [noteKind, setNoteKind] = useState<ReadingNoteKind>("note");
  const [noteBody, setNoteBody] = useState("");
  const [noteExcerpt, setNoteExcerpt] = useState("");
  const [noteBlockId, setNoteBlockId] = useState("");

  // 全馆研究 / 专题报告的「原文依据」用 Link state 携带引文跳转过来
  const linkedReference = (location.state as { reference?: SourceReference } | null)
    ?.reference;
  const handleHighlightNotFound = useCallback(
    () => setHighlightNotice("当前正文中未能精确高亮该引文"),
    [],
  );

  const handleFontChange = (next: ReadingFontSize) => {
    setFontSize(next);
    saveReadingFontSize(next);
  };

  const handleCopyMarkdown = async () => {
    const md = detail.data?.article.markdown;
    if (!md) {
      return;
    }
    try {
      await navigator.clipboard.writeText(md);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      setActionError("复制失败，请手动选中正文复制");
    }
  };

  const handleOpenSource = async () => {
    const url = detail.data?.article.source_url;
    if (!url) {
      return;
    }
    try {
      await openUrl(url);
    } catch (err) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleToggleFavorite = async () => {
    if (!detail.data) {
      return;
    }
    setActionError(null);
    try {
      await setFavorite.mutateAsync({
        articleId: detail.data.article.id,
        favorite: detail.data.reading_state.favorited_at == null,
      });
    } catch (err) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleStatusChange = async (status: ReadingStatus) => {
    if (!detail.data) {
      return;
    }
    setActionError(null);
    try {
      await setStatus.mutateAsync({
        articleId: detail.data.article.id,
        status,
      });
    } catch (err) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleLocateEvidence = (item: EvidenceItem) => {
    setHighlightFromLink(false);
    const block = detail.data?.blocks.find((b) => b.block_id === item.blockId);
    setHighlightNotice(null);
    setHighlight({
      blockId: item.blockId,
      blockText: block?.text ?? item.quote,
      quote: item.quote,
      nonce: Date.now(),
    });
  };

  const locateReference = useCallback(
    (ref: SourceReference) => {
      const block = detail.data?.blocks.find((b) => b.block_id === ref.blockId);
      setHighlightNotice(null);
      setHighlight({
        blockId: ref.blockId,
        blockText: block?.text ?? ref.quote,
        quote: ref.quote,
        nonce: Date.now(),
      });
    },
    [detail.data],
  );

  // 跳转带来的引文在正文就绪后只定位一次；之后收藏、改状态等引起的重渲染
  // 不会把页面重新滚回引文（若把引文常驻为 prop，detail 缓存每次更新都会重触发高亮）
  const linkedReferenceLocated = useRef(false);
  useEffect(() => {
    if (linkedReferenceLocated.current || !detail.data || linkedReference?.articleId !== articleId) {
      return;
    }
    linkedReferenceLocated.current = true;
    setHighlightFromLink(true);
    locateReference(linkedReference);
  }, [articleId, detail.data, linkedReference, locateReference]);

  const handleLocateReference = (ref: SourceReference) => {
    setHighlightFromLink(false);
    locateReference(ref);
  };

  const handleOpenCreateNote = () => {
    const sel = window.getSelection()?.toString().trim() ?? "";
    const matched = sel && detail.data ? detail.data.blocks.find((b) => b.text.includes(sel)) : undefined;
    setNoteTitle(detail.data?.article.title.slice(0, 60) ?? "");
    setNoteKind("note");
    setNoteBody("");
    setNoteExcerpt(matched ? sel.slice(0, 2000) : "");
    setNoteBlockId(matched?.block_id ?? "");
    setNoteOpen(true);
  };

  const handleSaveArticleNote = async () => {
    if (!detail.data || !noteTitle.trim()) {
      return;
    }
    setActionError(null);
    try {
      await callIpc(() =>
        commands.createReadingNote({
          title: noteTitle.trim(),
          content_md: noteBody,
          note_kind: noteKind,
          tags: [],
          source_article_id: detail.data.article.id,
          source_block_id: noteBlockId || null,
          source_excerpt: noteExcerpt || null,
          source_turn_id: null,
        }),
      );
      // 笔记列表页此刻未挂载，属于非激活查询：默认的失效只会标记过期、不会立刻重取，
      // 返回列表时会先闪现旧缓存。refetchType "all" 让缓存先更新完再关闭对话框，返回即见新笔记。
      await qc.invalidateQueries({ queryKey: ["reading", "notes"], refetchType: "all" });
      await qc.invalidateQueries({
        queryKey: queryKeys.reading.profileStats(),
        refetchType: "all",
      });
      setNoteOpen(false);
    } catch (err) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleQuoteSelection = () => {
    const sel = window.getSelection()?.toString().trim() ?? "";
    if (!sel || !detail.data) {
      return;
    }
    const matched = detail.data.blocks.find((b) => b.text.includes(sel));
    if (!matched) {
      setActionError("请选择单个段落内的连续原文后再提问");
      return;
    }
    setActionError(null);
    setChatSelection({ blockId: matched.block_id, quote: sel.slice(0, 2000) });
    setPanelOpen(true);
    setPanelTab("chat");
  };

  if (detail.isLoading) {
    return (
      <div className="mx-auto flex w-full max-w-4xl flex-col gap-4 p-8">
        <Skeleton className="h-8 w-2/3" />
        <Skeleton className="h-4 w-1/3" />
        <Skeleton className="h-64 w-full" />
      </div>
    );
  }

  if (detail.error || !detail.data) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-4 p-8">
        <p className="text-sm text-destructive">
          {detail.error ? toIpcError(detail.error).message : "未找到这篇文章"}
        </p>
        <Button type="button" variant="outline" onClick={() => navigate("/reading")}>
          返回阅读馆
        </Button>
      </div>
    );
  }

  const { article, reading_state: state, versions } = detail.data;
  const isFavorite = state.favorited_at != null;
  const otherVersions = versions.filter((v) => v.id !== article.id);

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b bg-background px-4 py-2">
        <div className="flex items-center gap-2">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => navigate("/reading")}
          >
            <ArrowLeft className="mr-1.5 size-4" />
            返回
          </Button>
          {versions.length > 1 && (
            <Select
              value={article.id}
              onValueChange={(nextId) => navigate(`/reading/${nextId}`)}
            >
              <SelectTrigger className="h-8 w-44 text-xs" aria-label="切换版本">
                <SelectValue placeholder="版本" />
              </SelectTrigger>
              <SelectContent>
                {versions.map((ver, idx) => (
                  <SelectItem key={ver.id} value={ver.id}>
                    {idx === 0 ? "最新" : `历史 ${versions.length - idx}`} ·{" "}
                    {formatReadingDate(ver.created_at)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <Select
            value={state.status}
            onValueChange={(v) => void handleStatusChange(v as ReadingStatus)}
          >
            <SelectTrigger className="h-8 w-24 text-xs" aria-label="阅读状态">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {READING_STATUS_OPTIONS.map((opt) => (
                <SelectItem key={opt.value} value={opt.value}>
                  {opt.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Select
            value={fontSize}
            onValueChange={(v) => handleFontChange(v as ReadingFontSize)}
          >
            <SelectTrigger className="h-8 w-20 text-xs" aria-label="字号">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="sm">小号</SelectItem>
              <SelectItem value="md">标准</SelectItem>
              <SelectItem value="lg">大号</SelectItem>
            </SelectContent>
          </Select>

          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={isFavorite ? "取消收藏" : "收藏"}
            onClick={() => void handleToggleFavorite()}
          >
            <Star
              className={cn(
                "size-4",
                isFavorite ? "fill-amber-400 text-amber-500" : "text-muted-foreground",
              )}
            />
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label="复制正文"
            onClick={() => void handleCopyMarkdown()}
          >
            {copied ? <Check className="size-4 text-emerald-600" /> : <Copy className="size-4" />}
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label="打开原文"
            onClick={() => void handleOpenSource()}
          >
            <ExternalLink className="size-4" />
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={focusMode ? "退出专注" : "专注阅读"}
            onClick={() => setFocusMode((v) => !v)}
          >
            {focusMode ? <Minimize2 className="size-4" /> : <Maximize2 className="size-4" />}
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label="记阅读笔记"
            onClick={handleOpenCreateNote}
          >
            <NotebookPen className="size-4 text-muted-foreground" />
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={panelOpen ? "隐藏分析栏" : "打开分析栏"}
            onClick={() => setPanelOpen((v) => !v)}
          >
            <PanelRight className={cn("size-4", panelOpen && "text-primary")} />
          </Button>

          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label="删除文章"
            onClick={() => setDeleteOpen(true)}
          >
            <Trash2 className="size-4 text-muted-foreground hover:text-destructive" />
          </Button>
        </div>
      </div>

      {actionError && (
        <div className="border-b border-destructive/30 bg-destructive/10 px-4 py-1.5 text-xs text-destructive">
          {actionError}
        </div>
      )}

      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div className="min-w-0 flex-1 overflow-y-auto">
          {highlight && (
            <div className="sticky top-0 z-10 flex items-center justify-between gap-2 border-b bg-background/95 px-4 py-1.5 text-xs backdrop-blur">
              <span className="truncate text-muted-foreground">
                {highlightNotice ?? `已定位原文片段 ${highlight.blockId}`}
              </span>
              <Button
                type="button"
                size="sm"
                variant="ghost"
                className="h-6 px-2 text-xs"
                onClick={() => {
                  setHighlight(null);
                  setHighlightNotice(null);
                  // 从研究报告 / 专题报告跳转而来：返回来源页；页内定位：回到分析栏
                  if (highlightFromLink) {
                    navigate(-1);
                    return;
                  }
                  setPanelOpen(true);
                }}
              >
                返回报告
              </Button>
            </div>
          )}
          <article className={cn("mx-auto w-full px-6 py-8", focusMode ? "max-w-3xl" : "max-w-4xl")}>
            {!focusMode && (
              <header className="mb-8 border-b pb-5">
                <h1 className="text-2xl font-bold tracking-tight">{article.title}</h1>
                <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-xs text-muted-foreground">
                  <Badge variant="outline" className="font-normal">
                    {article.source_domain}
                  </Badge>
                  {article.author && <span>{article.author}</span>}
                  {article.published_at && <span>发布于 {article.published_at}</span>}
                  <span>保存于 {formatReadingDate(article.created_at)}</span>
                  {article.image_count > 0 && <span>{article.image_count} 张本地图片</span>}
                </div>
              </header>
            )}

            <MarkdownViewer
              markdown={article.markdown}
              fontSize={fontSize}
              highlight={highlight}
              onHighlightNotFound={handleHighlightNotFound}
            />
          </article>
        </div>

        {panelOpen && !focusMode && (
          <>
            <button
              type="button"
              aria-label="关闭侧栏"
              onClick={() => setPanelOpen(false)}
              className="fixed inset-0 z-20 bg-black/25 lg:hidden"
            />
            <aside className="fixed inset-y-0 right-0 z-30 flex w-[min(390px,92vw)] shrink-0 flex-col border-l bg-background shadow-xl lg:static lg:z-auto lg:w-[390px] lg:shadow-none">
              <div className="flex items-center justify-between border-b px-3 py-1.5 text-xs">
                <div className="flex items-center gap-1 rounded bg-muted/40 p-0.5">
                  <button
                    type="button"
                    onClick={() => setPanelTab("analysis")}
                    className={cn(
                      "rounded px-2.5 py-1 transition-colors",
                      panelTab === "analysis"
                        ? "bg-background font-medium text-foreground shadow-xs"
                        : "text-muted-foreground hover:text-foreground",
                    )}
                  >
                    分析
                  </button>
                  <button
                    type="button"
                    onClick={() => setPanelTab("chat")}
                    className={cn(
                      "rounded px-2.5 py-1 transition-colors",
                      panelTab === "chat"
                        ? "bg-background font-medium text-foreground shadow-xs"
                        : "text-muted-foreground hover:text-foreground",
                    )}
                  >
                    助手
                  </button>
                </div>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  className="h-7 px-2 text-xs text-muted-foreground"
                  onClick={handleQuoteSelection}
                >
                  引用选文
                </Button>
              </div>
              <div className="min-h-0 flex-1 overflow-hidden">
                {panelTab === "analysis" ? (
                  <AnalysisPanel
                    articleId={article.id}
                    imageCount={article.image_count}
                    onLocateEvidence={handleLocateEvidence}
                  />
                ) : (
                  <ArticleChatPanel
                    articleId={article.id}
                    contentHash={article.content_hash}
                    selection={chatSelection}
                    onClearSelection={() => setChatSelection(null)}
                    onLocateReference={handleLocateReference}
                  />
                )}
              </div>
            </aside>
          </>
        )}
      </div>

      <Dialog open={noteOpen} onOpenChange={setNoteOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle className="text-base">记阅读笔记</DialogTitle>
          </DialogHeader>
          <div className="space-y-3 text-xs">
            <div className="grid gap-2 sm:grid-cols-[1fr_130px]">
              <div className="space-y-1">
                <Label className="text-xs">标题</Label>
                <Input value={noteTitle} onChange={(e) => setNoteTitle(e.target.value)} />
              </div>
              <div className="space-y-1">
                <Label className="text-xs">类型</Label>
                <Select value={noteKind} onValueChange={(v) => setNoteKind(v as ReadingNoteKind)}>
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
            {noteExcerpt && (
              <blockquote className="rounded border-l-2 border-primary/50 bg-muted/40 p-2 text-muted-foreground">
                {noteExcerpt}
              </blockquote>
            )}
            <div className="space-y-1">
              <Label className="text-xs">正文</Label>
              <Textarea rows={4} value={noteBody} onChange={(e) => setNoteBody(e.target.value)} />
            </div>
          </div>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={() => setNoteOpen(false)}>
              取消
            </Button>
            <Button
              type="button"
              disabled={!noteTitle.trim()}
              onClick={() => void handleSaveArticleNote()}
            >
              保存笔记
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <DeleteArticleDialog
        articleId={deleteOpen ? article.id : null}
        articleTitle={article.title}
        onOpenChange={setDeleteOpen}
        onDeleted={() => {
          const fallback = otherVersions[0];
          navigate(fallback ? `/reading/${fallback.id}` : "/reading", { replace: true });
        }}
      />
    </div>
  );
}
