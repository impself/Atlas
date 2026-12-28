import { useMemo, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Clock,
  Folder,
  FolderPlus,
  Inbox,
  Layers,
  Pencil,
  Star,
  Trash2,
} from "lucide-react";
import type { PromptCategory } from "@/bindings";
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
import { toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import {
  useCreatePromptCategory,
  useDeletePromptCategory,
  useUpdatePromptCategory,
} from "./api";

export const PROMPT_DRAG_CATEGORY = "application/x-atlas-prompt-category";
export const PROMPT_DRAG_ITEM = "application/x-atlas-prompt-item";

export type PromptScope =
  | { kind: "all" }
  | { kind: "favorites" }
  | { kind: "recent_used" }
  | { kind: "uncategorized" }
  | { kind: "category"; categoryId: string };

interface PromptCategoryTreeProps {
  categories: PromptCategory[];
  scope: PromptScope;
  onSelectScope: (scope: PromptScope) => void;
  onMovePromptToCategory: (promptId: string, targetCategoryId: string) => void;
  onActionError: (message: string | null) => void;
}

/** 提示词左侧导航：智能视图（全部/收藏/最近使用/未分类）+ 自定义多级分类树。 */
export function PromptCategoryTree({
  categories,
  scope,
  onSelectScope,
  onMovePromptToCategory,
  onActionError,
}: PromptCategoryTreeProps) {
  const createCategory = useCreatePromptCategory();
  const updateCategory = useUpdatePromptCategory();
  const deleteCategory = useDeletePromptCategory();

  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [dragOverKey, setDragOverKey] = useState<string | null>(null);
  const [dialogState, setDialogState] = useState<
    | { mode: "create"; parentId: string | null; value: string }
    | { mode: "rename"; category: PromptCategory; value: string }
    | null
  >(null);
  const [pendingDelete, setPendingDelete] = useState<PromptCategory | null>(null);

  const childrenMap = useMemo(() => {
    const map = new Map<string, PromptCategory[]>();
    for (const cat of categories) {
      const key = cat.parent_id ?? "__root__";
      const list = map.get(key) ?? [];
      list.push(cat);
      map.set(key, list);
    }
    for (const list of map.values()) {
      list.sort((a, b) => a.sort_order - b.sort_order || a.name.localeCompare(b.name, "zh-CN"));
    }
    return map;
  }, [categories]);

  const toggleExpand = (id: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  };

  const handleSubmitDialog = async () => {
    if (!dialogState) return;
    const trimmed = dialogState.value.trim();
    if (trimmed === "") return;
    try {
      onActionError(null);
      if (dialogState.mode === "create") {
        const created = await createCategory.mutateAsync({
          parent_id: dialogState.parentId,
          name: trimmed,
        });
        if (dialogState.parentId) {
          setExpanded((prev) => new Set(prev).add(dialogState.parentId ?? ""));
        }
        onSelectScope({ kind: "category", categoryId: created.id });
      } else {
        await updateCategory.mutateAsync({
          id: dialogState.category.id,
          input: { name: trimmed },
        });
      }
      setDialogState(null);
    } catch (err: unknown) {
      onActionError(toIpcError(err).message);
    }
  };

  const handleConfirmDelete = async () => {
    if (!pendingDelete) return;
    try {
      onActionError(null);
      const deletingId = pendingDelete.id;
      await deleteCategory.mutateAsync(deletingId);
      setPendingDelete(null);
      if (scope.kind === "category" && scope.categoryId === deletingId) {
        onSelectScope({ kind: "uncategorized" });
      }
    } catch (err: unknown) {
      setPendingDelete(null);
      onActionError(toIpcError(err).message);
    }
  };

  const handleDropOnTarget = (event: React.DragEvent, targetCategoryId: string) => {
    event.preventDefault();
    setDragOverKey(null);
    const promptId = event.dataTransfer.getData(PROMPT_DRAG_ITEM);
    if (promptId) {
      onMovePromptToCategory(promptId, targetCategoryId);
      return;
    }
    const categoryId = event.dataTransfer.getData(PROMPT_DRAG_CATEGORY);
    if (categoryId && categoryId !== targetCategoryId) {
      onActionError(null);
      updateCategory.mutate(
        { id: categoryId, input: { parent_id: targetCategoryId } },
        { onError: (err) => onActionError(toIpcError(err).message) },
      );
    }
  };

  const renderNodes = (parentKey: string, depth: number): React.ReactNode => {
    const items = childrenMap.get(parentKey) ?? [];
    return items.map((cat) => {
      const hasChildren = (childrenMap.get(cat.id)?.length ?? 0) > 0;
      const isExpanded = expanded.has(cat.id);
      const active = scope.kind === "category" && scope.categoryId === cat.id;
      const isDragOver = dragOverKey === cat.id;

      return (
        <div key={cat.id}>
          <div
            draggable
            onDragStart={(e) => {
              e.dataTransfer.setData(PROMPT_DRAG_CATEGORY, cat.id);
              e.dataTransfer.effectAllowed = "move";
            }}
            onDragOver={(e) => {
              e.preventDefault();
              setDragOverKey(cat.id);
            }}
            onDragLeave={() => setDragOverKey((cur) => (cur === cat.id ? null : cur))}
            onDrop={(e) => handleDropOnTarget(e, cat.id)}
            style={{ paddingLeft: `${8 + depth * 14}px` }}
            className={cn(
              "group flex items-center gap-1 rounded-md py-1 pr-1 text-xs transition-colors",
              active
                ? "bg-accent font-medium text-accent-foreground"
                : "text-foreground/80 hover:bg-muted/60",
              isDragOver && "bg-primary/10 ring-1 ring-primary",
            )}
          >
            <button
              type="button"
              aria-label={isExpanded ? "折叠分类" : "展开分类"}
              className={cn("shrink-0 p-0.5 text-muted-foreground", !hasChildren && "invisible")}
              onClick={() => toggleExpand(cat.id)}
            >
              {isExpanded ? <ChevronDown className="size-3" /> : <ChevronRight className="size-3" />}
            </button>
            <button
              type="button"
              onClick={() => onSelectScope({ kind: "category", categoryId: cat.id })}
              className="flex min-w-0 flex-1 items-center gap-1.5 py-0.5 text-left"
            >
              <Folder className="size-3.5 shrink-0 text-muted-foreground" />
              <span className="truncate">{cat.name}</span>
            </button>
            <div className="hidden items-center gap-0.5 group-hover:flex">
              <button
                type="button"
                title="新建子分类"
                aria-label="新建子分类"
                onClick={() => setDialogState({ mode: "create", parentId: cat.id, value: "" })}
                className="rounded p-0.5 text-muted-foreground hover:bg-background hover:text-foreground"
              >
                <FolderPlus className="size-3" />
              </button>
              <button
                type="button"
                title="重命名分类"
                aria-label="重命名分类"
                onClick={() => setDialogState({ mode: "rename", category: cat, value: cat.name })}
                className="rounded p-0.5 text-muted-foreground hover:bg-background hover:text-foreground"
              >
                <Pencil className="size-3" />
              </button>
              <button
                type="button"
                title="删除分类（提示词保留并归入未分类）"
                aria-label="删除分类"
                onClick={() => setPendingDelete(cat)}
                className="rounded p-0.5 text-muted-foreground hover:bg-background hover:text-destructive"
              >
                <Trash2 className="size-3" />
              </button>
            </div>
          </div>
          {hasChildren && isExpanded && renderNodes(cat.id, depth + 1)}
        </div>
      );
    });
  };

  const quickItemClass = (active: boolean) =>
    cn(
      "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-xs transition-colors",
      active ? "bg-accent font-medium text-accent-foreground" : "text-foreground/80 hover:bg-muted/60",
    );

  return (
    <aside className="flex w-56 shrink-0 flex-col border-r bg-muted/10">
      <div className="flex h-12 items-center justify-between border-b px-3">
        <span className="text-xs font-semibold tracking-wide text-muted-foreground">提示词分类</span>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          title="新建根分类"
          aria-label="新建根分类"
          onClick={() => setDialogState({ mode: "create", parentId: null, value: "" })}
        >
          <FolderPlus className="size-3.5" />
        </Button>
      </div>

      <div className="flex flex-col gap-0.5 border-b p-2">
        <button
          type="button"
          onClick={() => onSelectScope({ kind: "all" })}
          className={quickItemClass(scope.kind === "all")}
        >
          <Layers className="size-3.5 text-muted-foreground" />
          全部提示词
        </button>
        <button
          type="button"
          onClick={() => onSelectScope({ kind: "favorites" })}
          className={quickItemClass(scope.kind === "favorites")}
        >
          <Star className="size-3.5 text-amber-500" />
          收藏
        </button>
        <button
          type="button"
          onClick={() => onSelectScope({ kind: "recent_used" })}
          className={quickItemClass(scope.kind === "recent_used")}
        >
          <Clock className="size-3.5 text-muted-foreground" />
          最近使用
        </button>
        <div
          onDragOver={(e) => {
            e.preventDefault();
            setDragOverKey("__uncategorized__");
          }}
          onDragLeave={() => setDragOverKey((cur) => (cur === "__uncategorized__" ? null : cur))}
          onDrop={(e) => handleDropOnTarget(e, "")}
          className={cn(
            quickItemClass(scope.kind === "uncategorized"),
            dragOverKey === "__uncategorized__" && "bg-primary/10 ring-1 ring-primary",
          )}
        >
          <button
            type="button"
            onClick={() => onSelectScope({ kind: "uncategorized" })}
            className="flex flex-1 items-center gap-2 text-left"
          >
            <Inbox className="size-3.5 text-muted-foreground" />
            未分类
          </button>
        </div>
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto p-2">
        {categories.length === 0 ? (
          <p className="px-2 py-3 text-[11px] text-muted-foreground">
            暂无自定义分类。点击右上角图标创建，支持多级嵌套与拖放整理。
          </p>
        ) : (
          renderNodes("__root__", 0)
        )}
      </div>

      <Dialog open={dialogState !== null} onOpenChange={(open) => !open && setDialogState(null)}>
        <DialogContent className="max-w-sm">
          <DialogHeader>
            <DialogTitle>{dialogState?.mode === "rename" ? "重命名分类" : "新建分类"}</DialogTitle>
          </DialogHeader>
          <Input
            autoFocus
            value={dialogState?.value ?? ""}
            onChange={(e) =>
              setDialogState((prev) => (prev ? { ...prev, value: e.target.value } : null))
            }
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                void handleSubmitDialog();
              }
            }}
            placeholder="输入分类名称…"
          />
          <DialogFooter>
            <Button variant="outline" size="sm" onClick={() => setDialogState(null)}>
              取消
            </Button>
            <Button
              size="sm"
              disabled={!dialogState || dialogState.value.trim() === ""}
              onClick={() => void handleSubmitDialog()}
            >
              确认
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={pendingDelete !== null}
        onOpenChange={(open) => !open && setPendingDelete(null)}
        title="删除分类"
        description={`确认删除分类“${pendingDelete?.name ?? ""}”？该分类下的提示词会被完整保留并自动归入「未分类」，子分类会上移至上级。`}
        confirmLabel="删除分类"
        destructive
        pending={deleteCategory.isPending}
        onConfirm={handleConfirmDelete}
      />
    </aside>
  );
}
