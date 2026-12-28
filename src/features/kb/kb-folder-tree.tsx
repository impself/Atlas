import { useMemo, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Clock,
  Folder,
  FolderPlus,
  History,
  Pencil,
  Star,
  Trash2,
} from "lucide-react";
import type { KbFolder } from "@/bindings";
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
import { useCreateKbFolder, useDeleteKbFolder, useUpdateKbFolder } from "./api";

export const KB_DRAG_FOLDER = "application/x-atlas-kb-folder";
export const KB_DRAG_NOTE = "application/x-atlas-kb-note";

export type KbScope =
  | { kind: "all" }
  | { kind: "root" }
  | { kind: "favorites" }
  | { kind: "recent_accessed" }
  | { kind: "recent_updated" }
  | { kind: "folder"; folderId: string };

interface KbFolderTreeProps {
  folders: KbFolder[];
  scope: KbScope;
  onSelectScope: (scope: KbScope) => void;
  onMoveNoteToFolder: (noteId: string, targetFolderId: string) => void;
  onActionError: (message: string | null) => void;
}

/** 知识库左侧多级目录树（B1.4）：支持嵌套折叠、创建、改名、空目录删除及 HTML5 拖放移动。 */
export function KbFolderTree({
  folders,
  scope,
  onSelectScope,
  onMoveNoteToFolder,
  onActionError,
}: KbFolderTreeProps) {
  const createFolder = useCreateKbFolder();
  const updateFolder = useUpdateKbFolder();
  const deleteFolder = useDeleteKbFolder();

  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [dragOverKey, setDragOverKey] = useState<string | null>(null);
  const [dialogState, setDialogState] = useState<
    | { mode: "create"; parentId: string | null; value: string }
    | { mode: "rename"; folder: KbFolder; value: string }
    | null
  >(null);
  const [pendingDelete, setPendingDelete] = useState<KbFolder | null>(null);

  const childrenMap = useMemo(() => {
    const map = new Map<string, KbFolder[]>();
    for (const folder of folders) {
      const key = folder.parent_id ?? "__root__";
      const list = map.get(key) ?? [];
      list.push(folder);
      map.set(key, list);
    }
    for (const list of map.values()) {
      list.sort((a, b) => a.sort_order - b.sort_order || a.name.localeCompare(b.name, "zh-CN"));
    }
    return map;
  }, [folders]);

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
        const created = await createFolder.mutateAsync({
          parent_id: dialogState.parentId,
          name: trimmed,
        });
        if (dialogState.parentId) {
          setExpanded((prev) => new Set(prev).add(dialogState.parentId ?? ""));
        }
        onSelectScope({ kind: "folder", folderId: created.id });
      } else {
        await updateFolder.mutateAsync({
          id: dialogState.folder.id,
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
      await deleteFolder.mutateAsync(deletingId);
      setPendingDelete(null);
      if (scope.kind === "folder" && scope.folderId === deletingId) {
        onSelectScope({ kind: "all" });
      }
    } catch (err: unknown) {
      setPendingDelete(null);
      onActionError(toIpcError(err).message);
    }
  };

  const handleDropOnTarget = (event: React.DragEvent, targetFolderId: string) => {
    event.preventDefault();
    setDragOverKey(null);
    const noteId = event.dataTransfer.getData(KB_DRAG_NOTE);
    if (noteId) {
      onMoveNoteToFolder(noteId, targetFolderId);
      return;
    }
    const folderId = event.dataTransfer.getData(KB_DRAG_FOLDER);
    if (folderId && folderId !== targetFolderId) {
      onActionError(null);
      updateFolder.mutate(
        { id: folderId, input: { parent_id: targetFolderId } },
        {
          onError: (err) => onActionError(toIpcError(err).message),
        },
      );
    }
  };

  const renderNodes = (parentKey: string, depth: number): React.ReactNode => {
    const items = childrenMap.get(parentKey) ?? [];
    return items.map((folder) => {
      const hasChildren = (childrenMap.get(folder.id)?.length ?? 0) > 0;
      const isExpanded = expanded.has(folder.id);
      const active = scope.kind === "folder" && scope.folderId === folder.id;
      const isDragOver = dragOverKey === folder.id;

      return (
        <div key={folder.id}>
          <div
            draggable
            onDragStart={(e) => {
              e.dataTransfer.setData(KB_DRAG_FOLDER, folder.id);
              e.dataTransfer.effectAllowed = "move";
            }}
            onDragOver={(e) => {
              e.preventDefault();
              setDragOverKey(folder.id);
            }}
            onDragLeave={() => setDragOverKey((cur) => (cur === folder.id ? null : cur))}
            onDrop={(e) => handleDropOnTarget(e, folder.id)}
            style={{ paddingLeft: `${8 + depth * 14}px` }}
            className={cn(
              "group flex items-center gap-1 rounded-md pr-1 py-1 text-xs transition-colors",
              active ? "bg-accent font-medium text-accent-foreground" : "text-foreground/80 hover:bg-muted/60",
              isDragOver && "ring-1 ring-primary bg-primary/10",
            )}
          >
            <button
              type="button"
              aria-label={isExpanded ? "折叠目录" : "展开目录"}
              className={cn("shrink-0 p-0.5 text-muted-foreground", !hasChildren && "invisible")}
              onClick={() => toggleExpand(folder.id)}
            >
              {isExpanded ? <ChevronDown className="size-3" /> : <ChevronRight className="size-3" />}
            </button>
            <button
              type="button"
              onClick={() => onSelectScope({ kind: "folder", folderId: folder.id })}
              className="flex min-w-0 flex-1 items-center gap-1.5 py-0.5 text-left"
            >
              <Folder className="size-3.5 shrink-0 text-muted-foreground" />
              <span className="truncate">{folder.name}</span>
            </button>
            <div className="hidden items-center gap-0.5 group-hover:flex">
              <button
                type="button"
                title="新建子目录"
                aria-label="新建子目录"
                onClick={() => setDialogState({ mode: "create", parentId: folder.id, value: "" })}
                className="rounded p-0.5 text-muted-foreground hover:bg-background hover:text-foreground"
              >
                <FolderPlus className="size-3" />
              </button>
              <button
                type="button"
                title="重命名目录"
                aria-label="重命名目录"
                onClick={() => setDialogState({ mode: "rename", folder, value: folder.name })}
                className="rounded p-0.5 text-muted-foreground hover:bg-background hover:text-foreground"
              >
                <Pencil className="size-3" />
              </button>
              <button
                type="button"
                title="删除空目录"
                aria-label="删除空目录"
                onClick={() => setPendingDelete(folder)}
                className="rounded p-0.5 text-muted-foreground hover:bg-background hover:text-destructive"
              >
                <Trash2 className="size-3" />
              </button>
            </div>
          </div>
          {hasChildren && isExpanded && renderNodes(folder.id, depth + 1)}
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
        <span className="text-xs font-semibold tracking-wide text-muted-foreground">知识库</span>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          title="新建根目录"
          aria-label="新建根目录"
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
          <Folder className="size-3.5 text-muted-foreground" />
          全部笔记
        </button>
        <button
          type="button"
          onClick={() => onSelectScope({ kind: "favorites" })}
          className={quickItemClass(scope.kind === "favorites")}
        >
          <Star className="size-3.5 text-amber-500" />
          我的收藏
        </button>
        <button
          type="button"
          onClick={() => onSelectScope({ kind: "recent_accessed" })}
          className={quickItemClass(scope.kind === "recent_accessed")}
        >
          <Clock className="size-3.5 text-muted-foreground" />
          最近访问
        </button>
        <button
          type="button"
          onClick={() => onSelectScope({ kind: "recent_updated" })}
          className={quickItemClass(scope.kind === "recent_updated")}
        >
          <History className="size-3.5 text-muted-foreground" />
          最近编辑
        </button>
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto p-2">
        <div
          onDragOver={(e) => {
            e.preventDefault();
            setDragOverKey("__root__");
          }}
          onDragLeave={() => setDragOverKey((cur) => (cur === "__root__" ? null : cur))}
          onDrop={(e) => handleDropOnTarget(e, "")}
          className={cn(
            quickItemClass(scope.kind === "root"),
            dragOverKey === "__root__" && "ring-1 ring-primary bg-primary/10",
          )}
        >
          <button
            type="button"
            onClick={() => onSelectScope({ kind: "root" })}
            className="flex flex-1 items-center gap-2 text-left"
          >
            <Folder className="size-3.5 text-muted-foreground" />
            根目录笔记
          </button>
        </div>

        <div className="mt-1 flex flex-col gap-0.5">
          {folders.length === 0 ? (
            <p className="px-2 py-3 text-[11px] text-muted-foreground">
              暂无目录，点击右上角图标创建。拖放笔记到目录名可快速移动。
            </p>
          ) : (
            renderNodes("__root__", 0)
          )}
        </div>
      </div>

      <Dialog open={dialogState !== null} onOpenChange={(open) => !open && setDialogState(null)}>
        <DialogContent className="max-w-sm">
          <DialogHeader>
            <DialogTitle>{dialogState?.mode === "rename" ? "重命名目录" : "新建目录"}</DialogTitle>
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
            placeholder="输入目录名称…"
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
        title="删除目录"
        description={`确认删除空目录“${pendingDelete?.name ?? ""}”？若目录内仍有子目录或笔记，后端将拒绝删除并保留原内容。`}
        confirmLabel="删除"
        destructive
        pending={deleteFolder.isPending}
        onConfirm={handleConfirmDelete}
      />
    </aside>
  );
}
