import { useEffect, useRef, useState, type FormEvent } from "react";
import { SlidingNumber } from "@animate-ui/react/primitives/texts/sliding-number";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ClipboardPaste,
  ExternalLink,
  Library,
  Plus,
  Search,
  Star,
  Tags,
  Trash2,
} from "lucide-react";
import { useNavigate } from "react-router-dom";
import type { ArticleSort, ReadingStatus } from "@/bindings";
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
import { Skeleton } from "@/components/ui/skeleton";
import { SpotlightItem } from "@/components/ui/spotlight-card";
import { useDebouncedValue } from "@/hooks/use-debounced-value";
import { toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import {
  useArticles,
  useLibraryStats,
  useSaveArticleFromUrl,
  useSetArticleFavorite,
} from "./api";
import { useReadingCategories, useReadingTaskStore, useTagGraph } from "./ai-api";
import { commands } from "@/bindings";
import { callIpc } from "@/lib/ipc";
import { DeleteArticleDialog } from "./delete-article-dialog";
import { TagGraphDialog } from "./tag-graph-dialog";
import {
  formatReadingDate,
  loadReadingListScroll,
  READING_STATUS_LABELS,
  READING_STATUS_OPTIONS,
  saveReadingListScroll,
} from "./reading-helpers";

const ALL = "all";

export function ReadingHomePage() {
  const navigate = useNavigate();
  const scrollRef = useRef<HTMLDivElement>(null);
  const restoredScrollRef = useRef(false);

  const [urlInput, setUrlInput] = useState("");
  const [importError, setImportError] = useState<string | null>(null);
  const [importNotice, setImportNotice] = useState<string | null>(null);
  const [searchText, setSearchText] = useState("");
  const debouncedQuery = useDebouncedValue(searchText, 220);
  const [favoriteOnly, setFavoriteOnly] = useState(false);
  const [unanalyzedOnly, setUnanalyzedOnly] = useState(false);
  const [categoryFilter, setCategoryFilter] = useState<string>(ALL);
  const [tagFilter, setTagFilter] = useState<string>(ALL);
  const [tagDialogOpen, setTagDialogOpen] = useState(false);
  const [statusFilter, setStatusFilter] = useState<ReadingStatus | typeof ALL>(ALL);
  const [sort, setSort] = useState<ArticleSort>("newest");
  const [deleteTarget, setDeleteTarget] = useState<{ id: string; title: string } | null>(null);

  const stats = useLibraryStats();
  const categories = useReadingCategories();
  const tagGraph = useTagGraph();
  const articles = useArticles({
    query: debouncedQuery.trim() === "" ? null : debouncedQuery.trim(),
    favorite_only: favoriteOnly ? true : null,
    unanalyzed_only: unanalyzedOnly ? true : null,
    category: categoryFilter === ALL ? null : categoryFilter,
    tag: tagFilter === ALL ? null : tagFilter,
    status: statusFilter === ALL ? null : statusFilter,
    sort,
  });
  const saveArticle = useSaveArticleFromUrl();
  const setFavorite = useSetArticleFavorite();

  useEffect(() => {
    if (restoredScrollRef.current || !articles.data || !scrollRef.current) {
      return;
    }
    const saved = loadReadingListScroll();
    if (saved > 0) {
      scrollRef.current.scrollTop = saved;
    }
    restoredScrollRef.current = true;
  }, [articles.data]);

  const handlePasteClipboard = async () => {
    setImportError(null);
    try {
      const text = await navigator.clipboard.readText();
      const trimmed = text.trim();
      if (!trimmed) {
        setImportError("剪贴板里没有可用链接");
        return;
      }
      setUrlInput(trimmed);
    } catch {
      setImportError("无法读取剪贴板，请直接粘贴到输入框");
    }
  };

  const handleImportSubmit = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = urlInput.trim();
    if (!trimmed || saveArticle.isPending) {
      return;
    }
    setImportError(null);
    setImportNotice(null);
    try {
      const result = await saveArticle.mutateAsync(trimmed);
      setUrlInput("");
      if (result.duplicated) {
        setImportNotice("已存在相同版本，已直接定位到已有文章");
      } else if (result.warnings.length > 0) {
        setImportNotice(`已保存，提醒：${result.warnings.join("；")}`);
      } else if (result.skipped_images > 0) {
        setImportNotice(`已保存，有 ${result.skipped_images} 张图片未能下载`);
      } else {
        setImportNotice("文章已离线保存");
      }
      navigate(`/reading/${result.article.article.id}`);
    } catch (err) {
      setImportError(toIpcError(err).message);
    }
  };

  const handleBackgroundImport = async () => {
    const trimmed = urlInput.trim();
    if (!trimmed) {
      return;
    }
    setImportError(null);
    setImportNotice(null);
    try {
      const task = await callIpc(() => commands.startArticleImportTask(trimmed));
      useReadingTaskStore.getState().upsertTask(task);
      useReadingTaskStore.getState().setOpen(true);
      setUrlInput("");
      setImportNotice("已加入后台导入队列，可在任务面板随时取消");
    } catch (err) {
      setImportError(toIpcError(err).message);
    }
  };

  const handleOpenArticle = (id: string) => {
    if (scrollRef.current) {
      saveReadingListScroll(scrollRef.current.scrollTop);
    }
    navigate(`/reading/${id}`);
  };

  const handleToggleFavorite = async (articleId: string, next: boolean) => {
    try {
      await setFavorite.mutateAsync({ articleId, favorite: next });
    } catch (err) {
      setImportError(toIpcError(err).message);
    }
  };

  const libStats = stats.data;
  const rows = articles.data ?? [];

  return (
    <div
      ref={scrollRef}
      onScroll={(e) => saveReadingListScroll(e.currentTarget.scrollTop)}
      className="flex h-full min-h-0 flex-1 flex-col overflow-y-auto"
    >
      <div className="mx-auto flex w-full max-w-6xl flex-col gap-6 px-6 py-6">
        <header className="flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              <Library className="size-5 text-muted-foreground" />
              <h1 className="text-xl font-semibold tracking-tight">阅读馆</h1>
            </div>
            <div className="flex items-center gap-2">
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => setTagDialogOpen(true)}
              >
                <Tags className="mr-1.5 size-3.5" />
                整理标签
              </Button>
              <Button
                type="button"
                variant={unanalyzedOnly ? "default" : "outline"}
                size="sm"
                onClick={() => setUnanalyzedOnly((v) => !v)}
              >
                待分析
              </Button>
              <Button
                type="button"
                variant={favoriteOnly ? "default" : "outline"}
                size="sm"
                onClick={() => setFavoriteOnly((v) => !v)}
              >
                <Star className={cn("mr-1.5 size-3.5", favoriteOnly && "fill-current")} />
                只看收藏
              </Button>
            </div>
          </div>

          <form onSubmit={(e) => void handleImportSubmit(e)} className="flex flex-wrap gap-2">
            <Input
              data-quick-create
              value={urlInput}
              onChange={(e) => setUrlInput(e.target.value)}
              placeholder="输入文章链接"
              className="min-w-60 flex-1"
              aria-label="文章链接"
            />
            <Button type="button" variant="outline" onClick={() => void handlePasteClipboard()}>
              <ClipboardPaste className="mr-1.5 size-4" />
              粘贴链接
            </Button>
            <Button
              type="button"
              variant="outline"
              disabled={urlInput.trim() === ""}
              onClick={() => void handleBackgroundImport()}
            >
              后台导入
            </Button>
            <Button type="submit" disabled={saveArticle.isPending || urlInput.trim() === ""}>
              <Plus className="mr-1.5 size-4" />
              {saveArticle.isPending ? "保存中…" : "保存文章"}
            </Button>
          </form>

          {importError && <p className="text-xs text-destructive">{importError}</p>}
          {importNotice && <p className="text-xs text-muted-foreground">{importNotice}</p>}
        </header>

        <section className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <SpotlightItem className="rounded-lg border bg-card p-3.5">
            <div className="text-xs text-muted-foreground">已保存文章</div>
            <div className="mt-1 text-2xl font-semibold tabular-nums">
              <SlidingNumber number={libStats?.total_articles ?? 0} />
            </div>
          </SpotlightItem>
          <SpotlightItem className="rounded-lg border bg-card p-3.5">
            <div className="text-xs text-muted-foreground">已收藏</div>
            <div className="mt-1 text-2xl font-semibold tabular-nums">
              <SlidingNumber number={libStats?.favorite_count ?? 0} />
            </div>
          </SpotlightItem>
          <SpotlightItem className="rounded-lg border bg-card p-3.5">
            <div className="text-xs text-muted-foreground">待分析</div>
            <div className="mt-1 text-2xl font-semibold tabular-nums">
              <SlidingNumber number={libStats?.unanalyzed_count ?? 0} />
            </div>
          </SpotlightItem>
          <SpotlightItem className="rounded-lg border bg-card p-3.5">
            <div className="text-xs text-muted-foreground">待分类</div>
            <div className="mt-1 text-2xl font-semibold tabular-nums">
              <SlidingNumber number={libStats?.uncategorized_count ?? 0} />
            </div>
          </SpotlightItem>
        </section>

        {libStats && libStats.favorite_sources.length > 0 && (
          <section className="flex flex-wrap items-center gap-2">
            <span className="text-xs text-muted-foreground">收藏来源</span>
            {libStats.favorite_sources.map((src) => (
              <Badge key={src.domain} variant="secondary" className="gap-1.5 font-normal">
                <span>{src.domain}</span>
                <span className="tabular-nums opacity-70">{src.count}</span>
              </Badge>
            ))}
          </section>
        )}

        <section className="flex flex-wrap items-center gap-2">
          <div className="relative min-w-52 flex-1">
            <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
              value={searchText}
              onChange={(e) => setSearchText(e.target.value)}
              placeholder="搜索标题、作者或正文"
              className="pl-8"
              aria-label="搜索文章"
            />
          </div>

          <Select value={categoryFilter} onValueChange={setCategoryFilter}>
            <SelectTrigger className="w-32" aria-label="主题分类筛选">
              <SelectValue placeholder="主题分类" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL}>全部分类</SelectItem>
              {(categories.data ?? []).map((cat) => (
                <SelectItem key={cat.id} value={cat.id}>
                  {cat.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Select value={tagFilter} onValueChange={setTagFilter}>
            <SelectTrigger className="w-32" aria-label="标签筛选">
              <SelectValue placeholder="标签" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL}>全部标签</SelectItem>
              {(tagGraph.data?.tags ?? []).map((t) => (
                <SelectItem key={t.tag} value={t.tag}>
                  {t.tag}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Select
            value={statusFilter}
            onValueChange={(value) => setStatusFilter(value as ReadingStatus | typeof ALL)}
          >
            <SelectTrigger className="w-32" aria-label="阅读状态筛选">
              <SelectValue placeholder="阅读状态" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL}>全部状态</SelectItem>
              {READING_STATUS_OPTIONS.map((opt) => (
                <SelectItem key={opt.value} value={opt.value}>
                  {opt.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Select value={sort} onValueChange={(value) => setSort(value as ArticleSort)}>
            <SelectTrigger className="w-32" aria-label="排序方式">
              <SelectValue placeholder="排序" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="newest">最新保存</SelectItem>
              <SelectItem value="oldest">最早保存</SelectItem>
              <SelectItem value="title">按标题</SelectItem>
            </SelectContent>
          </Select>
        </section>

        {articles.isLoading ? (
          <div className="grid gap-3">
            <Skeleton className="h-20 w-full rounded-lg" />
            <Skeleton className="h-20 w-full rounded-lg" />
            <Skeleton className="h-20 w-full rounded-lg" />
          </div>
        ) : articles.error ? (
          <div className="rounded-lg border border-destructive/30 bg-destructive/5 p-6 text-sm text-destructive">
            {toIpcError(articles.error).message}
          </div>
        ) : rows.length === 0 ? (
          <div className="flex flex-col items-center justify-center rounded-lg border border-dashed py-16 text-center">
            <Library className="size-8 text-muted-foreground/60" />
            <p className="mt-3 text-sm font-medium">还没有匹配的文章</p>
            <p className="mt-1 text-xs text-muted-foreground">把文章链接粘贴到上方并点击保存</p>
          </div>
        ) : (
          <div className="grid gap-2.5">
            {rows.map((item) => (
              <SpotlightItem
                key={item.id}
                className="flex flex-col gap-2 rounded-lg border bg-card p-4 transition-colors sm:flex-row sm:items-center sm:justify-between"
              >
                <button
                  type="button"
                  onClick={() => handleOpenArticle(item.id)}
                  className="min-w-0 flex-1 text-left"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="truncate text-sm font-semibold">{item.title}</span>
                    {item.version_count > 1 && (
                      <Badge variant="outline" className="text-[11px] font-normal">
                        {item.version_count} 个版本
                      </Badge>
                    )}
                    <Badge variant="secondary" className="text-[11px] font-normal">
                      {READING_STATUS_LABELS[item.status]}
                    </Badge>
                  </div>
                  <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
                    <span>{item.source_domain}</span>
                    {item.author && <span>{item.author}</span>}
                    <span>{formatReadingDate(item.created_at)}</span>
                    {item.image_count > 0 && <span>{item.image_count} 张图片</span>}
                  </div>
                </button>

                <div className="flex shrink-0 items-center gap-1">
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    aria-label={item.is_favorite ? "取消收藏" : "收藏"}
                    onClick={() => void handleToggleFavorite(item.id, !item.is_favorite)}
                  >
                    <Star
                      className={cn(
                        "size-4",
                        item.is_favorite ? "fill-amber-400 text-amber-500" : "text-muted-foreground",
                      )}
                    />
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    aria-label="打开原文"
                    onClick={() => {
                      void openUrl(item.source_url).catch((err) =>
                        setImportError(toIpcError(err).message),
                      );
                    }}
                  >
                    <ExternalLink className="size-4 text-muted-foreground" />
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    aria-label="删除文章"
                    onClick={() => setDeleteTarget({ id: item.id, title: item.title })}
                  >
                    <Trash2 className="size-4 text-muted-foreground hover:text-destructive" />
                  </Button>
                </div>
              </SpotlightItem>
            ))}
          </div>
        )}
      </div>

      <DeleteArticleDialog
        articleId={deleteTarget?.id ?? null}
        articleTitle={deleteTarget?.title}
        onOpenChange={(open) => {
          if (!open) {
            setDeleteTarget(null);
          }
        }}
      />

      <TagGraphDialog open={tagDialogOpen} onOpenChange={setTagDialogOpen} />
    </div>
  );
}
