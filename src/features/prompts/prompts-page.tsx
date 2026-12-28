import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { SlidingNumber } from "@animate-ui/react/primitives/texts/sliding-number";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  Check,
  Copy,
  CopyPlus,
  DatabaseZap,
  Loader2,
  MessageSquareText,
  Pin,
  Plus,
  Search,
  SlidersHorizontal,
  Sparkles,
  Star,
  Trash2,
  X,
} from "lucide-react";
import { useSearchParams } from "react-router-dom";
import type { AiPromptOptimize, Prompt, PromptFilter, PromptSort } from "@/bindings";
import { SaveIndicator } from "@/components/save-indicator";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { useAiOptimizePrompt } from "@/features/ai/api";
import { useAutoSave } from "@/hooks/use-auto-save";
import { useDebouncedValue } from "@/hooks/use-debounced-value";
import { toIpcError } from "@/lib/ipc";
import { formatShortDate, SELECT_CLASS } from "@/lib/labels";
import { cn } from "@/lib/utils";
import {
  useCreatePrompt,
  useDeletePrompt,
  useDuplicatePrompt,
  useImportPromptVaultDb,
  usePromptCategories,
  usePromptDetail,
  usePrompts,
  usePromptTagStats,
  useRecordPromptUsed,
  useUpdatePrompt,
} from "./api";
import {
  PROMPT_DRAG_ITEM,
  PromptCategoryTree,
  type PromptScope,
} from "./prompt-category-tree";
import { extractPromptVariables, renderPromptTemplate } from "./variables";

interface PromptDraft {
  title: string;
  category_id: string;
  content: string;
  tags: string[];
}

function toDraft(p: Prompt): PromptDraft {
  return {
    title: p.title,
    category_id: p.category_id ?? "",
    content: p.content,
    tags: p.tags,
  };
}

/** 一级导航「提示词管理」（`/prompts`）：三栏原生设计、多级分类、自由标签、变量填参复制、AI 优化与 Vault 导入。 */
export function PromptsPage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const urlPromptId = searchParams.get("prompt") ?? "";

  const categoriesQuery = usePromptCategories();
  const tagsQuery = usePromptTagStats();
  const categories = useMemo(() => categoriesQuery.data ?? [], [categoriesQuery.data]);

  const [scope, setScope] = useState<PromptScope>({ kind: "all" });
  const [searchText, setSearchText] = useState("");
  const debouncedSearch = useDebouncedValue(searchText, 200);
  const [tagFilter, setTagFilter] = useState("");
  const [sort, setSort] = useState<PromptSort>("updated_desc");
  const [activeId, setActiveId] = useState(urlPromptId);
  const [draft, setDraft] = useState<PromptDraft | null>(null);
  const [tagInput, setTagInput] = useState("");
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);

  // 填参复制弹窗
  const [varsOpen, setVarsOpen] = useState(false);
  const [varValues, setVarValues] = useState<Record<string, string>>({});

  // AI 优化弹窗
  const aiOptimize = useAiOptimizePrompt();
  const [optimizeOpen, setOptimizeOpen] = useState(false);
  const [optimizeResult, setOptimizeResult] = useState<AiPromptOptimize | null>(null);
  const [optimizeError, setOptimizeError] = useState<string | null>(null);

  const createPrompt = useCreatePrompt();
  const updatePrompt = useUpdatePrompt();
  const recordUsed = useRecordPromptUsed();
  const duplicatePrompt = useDuplicatePrompt();
  const deletePrompt = useDeletePrompt();
  const importVault = useImportPromptVaultDb();

  useEffect(() => {
    if (urlPromptId && urlPromptId !== activeId) {
      setActiveId(urlPromptId);
    }
  }, [urlPromptId, activeId]);

  const listFilter: PromptFilter = useMemo(() => {
    const base: PromptFilter = {
      query: debouncedSearch.trim() || null,
      tag: tagFilter || null,
      sort: scope.kind === "recent_used" ? "last_used_desc" : sort,
    };
    switch (scope.kind) {
      case "favorites":
        return { ...base, favorite_only: true };
      case "recent_used":
        return { ...base, recent_used_only: true };
      case "uncategorized":
        return { ...base, uncategorized_only: true };
      case "category":
        return { ...base, category_id: scope.categoryId };
      case "all":
      default:
        return base;
    }
  }, [scope, debouncedSearch, tagFilter, sort]);

  const promptsQuery = usePrompts(listFilter);
  const detailQuery = usePromptDetail(activeId);
  const activePrompt = detailQuery.data ?? null;

  const onSave = useCallback(
    async (entityId: string, payload: PromptDraft) => {
      await updatePrompt.mutateAsync({
        id: entityId,
        input: {
          title: payload.title,
          category_id: payload.category_id,
          content: payload.content,
          tags: payload.tags,
        },
      });
    },
    [updatePrompt],
  );

  const autoSave = useAutoSave<PromptDraft>({
    dirtyKey: activePrompt ? `prompt:${activePrompt.id}` : "prompt:none",
    onSave,
  });

  const hydratedIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (!activePrompt) {
      hydratedIdRef.current = null;
      setDraft(null);
      return;
    }
    if (hydratedIdRef.current !== activePrompt.id) {
      hydratedIdRef.current = activePrompt.id;
      setDraft(toDraft(activePrompt));
      setTagInput("");
      setActionError(null);
      setOptimizeResult(null);
      setOptimizeError(null);
    }
  }, [activePrompt]);

  const selectPrompt = (id: string) => {
    setActiveId(id);
    const next = new URLSearchParams(searchParams);
    next.set("prompt", id);
    setSearchParams(next, { replace: true });
  };

  const patch = (partial: Partial<PromptDraft>) => {
    if (!activePrompt || !draft) return;
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(activePrompt.id, next);
  };

  const currentCategoryId = scope.kind === "category" ? scope.categoryId : null;

  useEffect(() => {
    if (
      !categoriesQuery.isPending &&
      draft &&
      draft.category_id !== "" &&
      !categories.some((c) => c.id === draft.category_id)
    ) {
      setDraft((prev) => (prev ? { ...prev, category_id: "" } : null));
    }
  }, [categories, categoriesQuery.isPending, draft]);

  const handleQuickCreate = async () => {
    if (createPrompt.isPending) {
      return;
    }
    try {
      setActionError(null);
      const created = await createPrompt.mutateAsync({
        category_id: currentCategoryId,
        title: "新建提示词",
        content: "",
        tags: tagFilter ? [tagFilter] : [],
      });
      selectPrompt(created.id);
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleAddTag = (raw: string) => {
    if (!draft) return;
    const additions = raw
      .split(/[,，]/)
      .map((s) => s.trim())
      .filter((s) => s !== "");
    if (additions.length === 0) return;
    const lowerSet = new Set(draft.tags.map((t) => t.toLowerCase()));
    const nextTags = [...draft.tags];
    for (const tag of additions) {
      if (!lowerSet.has(tag.toLowerCase())) {
        lowerSet.add(tag.toLowerCase());
        nextTags.push(tag);
      }
    }
    setTagInput("");
    if (nextTags.length !== draft.tags.length) {
      patch({ tags: nextTags });
    }
  };

  const handleCopyText = async (promptId: string, text: string) => {
    try {
      setActionError(null);
      await navigator.clipboard.writeText(text);
      await recordUsed.mutateAsync(promptId);
      setCopiedId(promptId);
      window.setTimeout(() => setCopiedId((cur) => (cur === promptId ? null : cur)), 1600);
    } catch (err: unknown) {
      setActionError(`复制失败：${toIpcError(err).message}`);
    }
  };

  const handleMovePromptToCategory = async (promptId: string, targetCategoryId: string) => {
    try {
      setActionError(null);
      if (hydratedIdRef.current === promptId) {
        await autoSave.flushNow();
      }
      const updated = await updatePrompt.mutateAsync({
        id: promptId,
        input: { category_id: targetCategoryId },
      });
      if (hydratedIdRef.current === updated.id) {
        setDraft((prev) =>
          prev ? { ...prev, category_id: updated.category_id ?? "" } : null,
        );
      }
      setNotice(`已移动“${updated.title}”至 ${updated.category_path}`);
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleImportVault = async () => {
    try {
      setActionError(null);
      const picked = await openDialog({
        multiple: false,
        filters: [{ name: "PromptVault SQLite", extensions: ["db", "sqlite", "sqlite3"] }],
      });
      if (typeof picked !== "string") return;
      const res = await importVault.mutateAsync(picked);
      setNotice(
        `导入完成：新增 ${res.imported_categories} 个分类、${res.imported_prompts} 条提示词（跳过已存在 ${res.skipped_prompts} 条）。`,
      );
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleDuplicate = async () => {
    if (!activePrompt) return;
    try {
      await autoSave.flushNow();
      const cloned = await duplicatePrompt.mutateAsync(activePrompt.id);
      selectPrompt(cloned.id);
      setNotice("已创建副本。");
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleDelete = async () => {
    if (!activePrompt) return;
    try {
      await deletePrompt.mutateAsync(activePrompt.id);
      autoSave.cancel();
      setConfirmDelete(false);
      setActiveId("");
      const next = new URLSearchParams(searchParams);
      next.delete("prompt");
      setSearchParams(next, { replace: true });
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleRunOptimize = async () => {
    if (!activePrompt) return;
    try {
      setOptimizeError(null);
      await autoSave.flushNow();
      setOptimizeResult(await aiOptimize.mutateAsync(activePrompt.id));
    } catch (err: unknown) {
      setOptimizeError(toIpcError(err).message);
    }
  };

  const categoryOptions = useMemo(() => {
    const byId = new Map(categories.map((c) => [c.id, c]));
    const buildPath = (cat: { id: string; parent_id?: string | null; name: string }): string => {
      const parts = [cat.name];
      let cur = cat.parent_id ?? null;
      let guard = 0;
      while (cur && guard < 32) {
        const parent = byId.get(cur);
        if (!parent) break;
        parts.push(parent.name);
        cur = parent.parent_id ?? null;
        guard += 1;
      }
      return parts.reverse().join(" / ");
    };
    return categories
      .map((c) => ({ id: c.id, label: buildPath(c) }))
      .sort((a, b) => a.label.localeCompare(b.label, "zh-CN"));
  }, [categories]);

  const prompts = promptsQuery.data ?? [];
  const variables = useMemo(() => extractPromptVariables(draft?.content ?? ""), [draft?.content]);
  const renderedPreview = useMemo(
    () => renderPromptTemplate(draft?.content ?? "", varValues),
    [draft?.content, varValues],
  );

  const scopeTitle = useMemo(() => {
    switch (scope.kind) {
      case "all":
        return "全部提示词";
      case "favorites":
        return "收藏";
      case "recent_used":
        return "最近使用";
      case "uncategorized":
        return "未分类";
      case "category":
        return categories.find((c) => c.id === scope.categoryId)?.name ?? "分类";
    }
  }, [categories, scope]);

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <PromptCategoryTree
        categories={categories}
        scope={scope}
        onSelectScope={setScope}
        onMovePromptToCategory={handleMovePromptToCategory}
        onActionError={setActionError}
      />

      <section className="flex w-80 shrink-0 flex-col border-r bg-background">
        <div className="flex h-12 items-center justify-between gap-2 border-b px-3">
          <div className="flex min-w-0 items-baseline gap-2">
            <h1 className="truncate text-sm font-semibold">{scopeTitle}</h1>
            <span className="text-[11px] text-muted-foreground tabular-nums">
              <SlidingNumber number={prompts.length} initiallyStable />
            </span>
          </div>
          <div className="flex items-center gap-1">
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              title="从 promptvault.db 幂等导入"
              aria-label="导入 promptvault.db"
              onClick={() => void handleImportVault()}
            >
              <DatabaseZap className="size-3.5" />
            </Button>
            <Button
              type="button"
              size="icon-xs"
              data-quick-create
              title="新建提示词（Ctrl/Cmd + N）"
              aria-label="新建提示词"
              disabled={createPrompt.isPending}
              onClick={() => void handleQuickCreate()}
            >
              <Plus className="size-3.5" />
            </Button>
          </div>
        </div>

        <div className="flex flex-col gap-2 border-b p-2.5">
          <div className="relative">
            <Search className="pointer-events-none absolute top-2 left-2.5 size-3.5 text-muted-foreground" />
            <Input
              value={searchText}
              onChange={(e) => setSearchText(e.target.value)}
              placeholder="搜索标题、正文、标签或分类…"
              className="h-8 pl-8 text-xs"
            />
          </div>
          <div className="flex items-center gap-1.5">
            <select
              aria-label="按标签筛选"
              className={cn(SELECT_CLASS, "h-7 min-w-0 flex-1")}
              value={tagFilter}
              onChange={(e) => setTagFilter(e.target.value)}
            >
              <option value="">全部标签</option>
              {tagsQuery.data?.map((stat) => (
                <option key={stat.tag} value={stat.tag}>
                  #{stat.tag} ({stat.count})
                </option>
              ))}
            </select>
            <select
              aria-label="排序方式"
              className={cn(SELECT_CLASS, "h-7 shrink-0")}
              value={sort}
              onChange={(e) => setSort(e.target.value as PromptSort)}
            >
              <option value="updated_desc">最近更新</option>
              <option value="last_used_desc">最近使用</option>
              <option value="usage_desc">使用最多</option>
            </select>
          </div>
        </div>

        <div className="flex min-h-0 flex-1 flex-col divide-y overflow-y-auto">
          {prompts.length === 0 ? (
            <div className="flex flex-col items-center gap-2 p-6 text-center text-xs text-muted-foreground">
              <MessageSquareText className="size-6 opacity-60" />
              <p>当前筛选下暂无提示词</p>
              <Button
                variant="outline"
                size="xs"
                disabled={createPrompt.isPending}
                onClick={() => void handleQuickCreate()}
              >
                新建第一条提示词
              </Button>
            </div>
          ) : (
            prompts.map((item) => {
              const selected = item.id === activeId;
              return (
                <button
                  key={item.id}
                  type="button"
                  draggable
                  onDragStart={(e) => {
                    e.dataTransfer.setData(PROMPT_DRAG_ITEM, item.id);
                    e.dataTransfer.effectAllowed = "move";
                  }}
                  onClick={() => selectPrompt(item.id)}
                  className={cn(
                    "flex w-full flex-col gap-1 px-3 py-2.5 text-left transition-colors hover:bg-muted/50",
                    selected && "bg-accent/70",
                  )}
                >
                  <div className="flex items-center gap-1.5">
                    {item.is_pinned && <Pin className="size-3 shrink-0 text-primary" />}
                    {item.is_favorite && (
                      <Star className="size-3 shrink-0 fill-amber-400 text-amber-500" />
                    )}
                    <span className="truncate text-xs font-medium">{item.title}</span>
                  </div>
                  <div className="flex items-center justify-between gap-2 text-[10px] text-muted-foreground">
                    <span className="truncate">{item.category_path}</span>
                    <span className="shrink-0 tabular-nums">
                      {item.usage_count > 0 ? `用 ${item.usage_count} 次` : formatShortDate(item.updated_at)}
                    </span>
                  </div>
                  {item.tags.length > 0 && (
                    <div className="flex flex-wrap gap-1 pt-0.5">
                      {item.tags.slice(0, 3).map((tag) => (
                        <Badge key={tag} variant="secondary" className="px-1.5 py-0 text-[10px]">
                          #{tag}
                        </Badge>
                      ))}
                    </div>
                  )}
                </button>
              );
            })
          )}
        </div>
      </section>

      <section className="flex min-w-0 flex-1 flex-col overflow-hidden bg-background">
        {actionError !== null && (
          <div role="alert" className="border-b bg-destructive/10 px-4 py-1.5 text-xs text-destructive">
            {actionError}
          </div>
        )}
        {notice !== null && (
          <div className="flex items-center justify-between border-b bg-emerald-500/10 px-4 py-1.5 text-xs text-emerald-700 dark:text-emerald-300">
            <span className="truncate">{notice}</span>
            <button type="button" className="ml-2 shrink-0 underline" onClick={() => setNotice(null)}>
              关闭
            </button>
          </div>
        )}

        {activePrompt && draft && hydratedIdRef.current === activePrompt.id ? (
          <>
            <header className="flex flex-wrap items-center gap-1.5 border-b px-5 py-2.5">
              <Input
                aria-label="提示词标题"
                value={draft.title}
                onChange={(e) => patch({ title: e.target.value })}
                className="h-8 min-w-48 flex-1 border-transparent px-1 text-base font-semibold shadow-none hover:border-input focus-visible:border-ring"
              />
              <SaveIndicator state={autoSave.saveState} error={autoSave.saveError} />
              <Button
                type="button"
                variant={activePrompt.is_pinned ? "secondary" : "ghost"}
                size="icon-sm"
                title={activePrompt.is_pinned ? "取消置顶" : "置顶提示词"}
                aria-label={activePrompt.is_pinned ? "取消置顶" : "置顶提示词"}
                onClick={() =>
                  updatePrompt.mutate(
                    {
                      id: activePrompt.id,
                      input: { is_pinned: !activePrompt.is_pinned },
                    },
                    { onError: (err) => setActionError(toIpcError(err).message) },
                  )
                }
              >
                <Pin className={cn("size-3.5", activePrompt.is_pinned && "text-primary")} />
              </Button>
              <Button
                type="button"
                variant={activePrompt.is_favorite ? "secondary" : "ghost"}
                size="icon-sm"
                title={activePrompt.is_favorite ? "取消收藏" : "收藏提示词"}
                aria-label={activePrompt.is_favorite ? "取消收藏" : "收藏提示词"}
                onClick={() =>
                  updatePrompt.mutate(
                    {
                      id: activePrompt.id,
                      input: { is_favorite: !activePrompt.is_favorite },
                    },
                    { onError: (err) => setActionError(toIpcError(err).message) },
                  )
                }
              >
                <Star
                  className={cn(
                    "size-4",
                    activePrompt.is_favorite && "fill-amber-400 text-amber-500",
                  )}
                />
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => {
                  setOptimizeError(null);
                  setOptimizeOpen(true);
                  if (!optimizeResult && !aiOptimize.isPending) {
                    void handleRunOptimize();
                  }
                }}
              >
                <Sparkles className="size-3.5" />
                AI 优化
              </Button>
              {variables.length > 0 && (
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    setVarValues({});
                    setVarsOpen(true);
                  }}
                >
                  <SlidersHorizontal className="size-3.5" />
                  填参复制 ({variables.length})
                </Button>
              )}
              <Button
                type="button"
                size="sm"
                onClick={() => void handleCopyText(activePrompt.id, draft.content)}
              >
                {copiedId === activePrompt.id ? (
                  <Check className="size-3.5" />
                ) : (
                  <Copy className="size-3.5" />
                )}
                {copiedId === activePrompt.id ? "已复制" : "复制"}
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                title="创建副本"
                aria-label="创建副本"
                onClick={() => void handleDuplicate()}
              >
                <CopyPlus className="size-4" />
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                title="删除提示词"
                aria-label="删除提示词"
                onClick={() => setConfirmDelete(true)}
              >
                <Trash2 className="size-4 text-muted-foreground hover:text-destructive" />
              </Button>
            </header>

            <div className="flex flex-wrap items-center gap-3 border-b bg-muted/20 px-5 py-2 text-xs">
              <div className="flex items-center gap-1.5">
                <span className="text-muted-foreground">分类：</span>
                <select
                  aria-label="所属分类"
                  className={cn(SELECT_CLASS, "h-7")}
                  value={draft.category_id}
                  onChange={(e) => patch({ category_id: e.target.value })}
                >
                  <option value="">未分类</option>
                  {categoryOptions.map((opt) => (
                    <option key={opt.id} value={opt.id}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>
              <div className="flex flex-1 flex-wrap items-center gap-1.5">
                <span className="text-muted-foreground">标签：</span>
                {draft.tags.map((tag) => (
                  <Badge key={tag} variant="secondary" className="gap-1 pr-1 text-[11px] font-normal">
                    #{tag}
                    <button
                      type="button"
                      aria-label={`移除标签 ${tag}`}
                      onClick={() => patch({ tags: draft.tags.filter((t) => t !== tag) })}
                      className="rounded-full p-0.5 hover:bg-muted-foreground/20"
                    >
                      <X className="size-2.5" />
                    </button>
                  </Badge>
                ))}
                <Input
                  value={tagInput}
                  onChange={(e) => setTagInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === ",") {
                      e.preventDefault();
                      handleAddTag(tagInput);
                    }
                  }}
                  onBlur={() => handleAddTag(tagInput)}
                  placeholder="输入标签回车…"
                  className="h-6 w-28 bg-background px-2 text-[11px]"
                />
              </div>
              <span className="shrink-0 text-[11px] text-muted-foreground tabular-nums">
                已使用 {activePrompt.usage_count} 次
                {activePrompt.last_used_at
                  ? ` · 最近 ${formatShortDate(activePrompt.last_used_at)}`
                  : ""}
              </span>
            </div>

            {variables.length > 0 && (
              <div className="flex flex-wrap items-center gap-1.5 border-b bg-primary/5 px-5 py-1.5 text-[11px]">
                <span className="text-muted-foreground">检测到变量占位符：</span>
                {variables.map((v) => (
                  <code
                    key={v}
                    className="rounded bg-background px-1.5 py-0.5 font-mono text-[11px] text-foreground shadow-2xs"
                  >
                    {`{{${v}}}`}
                  </code>
                ))}
              </div>
            )}

            <div className="flex min-h-0 flex-1 flex-col p-4">
              <Textarea
                aria-label="提示词正文"
                value={draft.content}
                onChange={(e) => patch({ content: e.target.value })}
                placeholder="在此编写纯文本提示词；使用 {{变量名}} 即可自动启用「填参复制」表单…"
                className="min-h-0 flex-1 resize-none bg-card p-4 font-mono text-[13px] leading-relaxed"
              />
            </div>
          </>
        ) : (
          <div className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center text-muted-foreground">
            <MessageSquareText className="size-10 opacity-50" />
            <div className="space-y-1">
              <p className="text-sm font-medium text-foreground">提示词管理</p>
              <p className="text-xs">
                集中管理高频提示词，自动识别 <code>{`{{变量}}`}</code> 填参复制、记录使用频率并接入 AI 一键优化。
              </p>
            </div>
            <div className="flex flex-wrap justify-center gap-2 pt-1">
              <Button
                size="sm"
                disabled={createPrompt.isPending}
                onClick={() => void handleQuickCreate()}
              >
                <Plus className="size-3.5" />
                新建提示词
              </Button>
              <Button variant="outline" size="sm" onClick={() => void handleImportVault()}>
                <DatabaseZap className="size-3.5" />
                从 promptvault.db 导入
              </Button>
            </div>
          </div>
        )}
      </section>

      <Dialog open={varsOpen} onOpenChange={setVarsOpen}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>填参复制 — {draft?.title}</DialogTitle>
            <DialogDescription>
              填写以下变量后实时预览，未填写的占位符将原样保留。复制时自动累计使用次数。
            </DialogDescription>
          </DialogHeader>
          <div className="grid max-h-[60vh] grid-cols-1 gap-3 overflow-y-auto pr-1 md:grid-cols-2">
            <div className="flex flex-col gap-2.5">
              {variables.map((name) => (
                <div key={name} className="flex flex-col gap-1">
                  <Label htmlFor={`var-${name}`} className="font-mono text-xs">
                    {`{{${name}}}`}
                  </Label>
                  <Textarea
                    id={`var-${name}`}
                    rows={2}
                    value={varValues[name] ?? ""}
                    onChange={(e) =>
                      setVarValues((prev) => ({ ...prev, [name]: e.target.value }))
                    }
                    placeholder={`输入 ${name}…`}
                    className="text-xs"
                  />
                </div>
              ))}
            </div>
            <div className="flex flex-col gap-1">
              <Label>实时预览</Label>
              <pre className="max-h-72 flex-1 overflow-auto rounded-md border bg-muted/35 p-3 font-mono text-xs whitespace-pre-wrap">
                {renderedPreview}
              </pre>
            </div>
          </div>
          <DialogFooter>
            <Button variant="outline" size="sm" onClick={() => setVarsOpen(false)}>
              取消
            </Button>
            <Button
              size="sm"
              onClick={() => {
                if (activePrompt) {
                  void handleCopyText(activePrompt.id, renderedPreview);
                }
                setVarsOpen(false);
              }}
            >
              <Copy className="size-3.5" />
              复制成品并计数
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={optimizeOpen} onOpenChange={setOptimizeOpen}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>AI 提示词优化建议</DialogTitle>
            <DialogDescription>
              自动保留原有 <code>{`{{变量}}`}</code> 占位符，强化角色定位、约束边界与输出格式。
            </DialogDescription>
          </DialogHeader>
          {optimizeError !== null && (
            <p role="alert" className="text-xs text-destructive">
              {optimizeError}
            </p>
          )}
          {aiOptimize.isPending && (
            <div className="flex items-center gap-2 py-6 text-xs text-muted-foreground">
              <Loader2 className="size-4 animate-spin" />
              正在分析并优化提示词…
            </div>
          )}
          {optimizeResult && (
            <div className="flex max-h-[55vh] flex-col gap-3 overflow-y-auto text-xs">
              {(optimizeResult.improvements?.length ?? 0) > 0 && (
                <div className="rounded-md border bg-muted/20 p-3">
                  <p className="font-semibold">改进说明</p>
                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                    {(optimizeResult.improvements ?? []).map((item, i) => (
                      <li key={i}>{item}</li>
                    ))}
                  </ul>
                </div>
              )}
              <pre className="whitespace-pre-wrap rounded-md border bg-card p-3 font-mono text-xs leading-relaxed">
                {optimizeResult.optimized_content}
              </pre>
            </div>
          )}
          <DialogFooter>
            <Button variant="outline" size="sm" onClick={() => setOptimizeOpen(false)}>
              取消
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={aiOptimize.isPending}
              onClick={() => void handleRunOptimize()}
            >
              重新生成
            </Button>
            {optimizeResult && (
              <Button
                size="sm"
                onClick={() => {
                  patch({ content: optimizeResult.optimized_content });
                  setOptimizeOpen(false);
                }}
              >
                替换当前正文
              </Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="删除提示词"
        description={`确认删除“${activePrompt?.title ?? ""}”？删除后将同步清理全文索引且无法恢复。`}
        confirmLabel="删除"
        destructive
        pending={deletePrompt.isPending}
        onConfirm={handleDelete}
      />
    </div>
  );
}
