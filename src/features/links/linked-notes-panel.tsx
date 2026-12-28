import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { BookOpen, Link2, Plus, Search, Unlink } from "lucide-react";
import type { NoteLinkSourceType } from "@/bindings";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { useKbNotes } from "@/features/kb/api";
import { useDebouncedValue } from "@/hooks/use-debounced-value";
import { toIpcError } from "@/lib/ipc";
import {
  useAddNoteReference,
  useReferencedNotes,
  useRemoveNoteReference,
} from "./api";

interface LinkedNotesPanelProps {
  sourceType: NoteLinkSourceType;
  sourceId: string;
  returnPath: string;
  title?: string;
}

/**
 * 共用的「关联知识笔记」面板（C1.3 / C3.4）：
 * 供项目概览、架构决策、面试题与知识笔记自身复用，支持搜索关联、去重、解除引用与带回来源跳转。
 */
export function LinkedNotesPanel({
  sourceType,
  sourceId,
  returnPath,
  title = "关联知识笔记",
}: LinkedNotesPanelProps) {
  const navigate = useNavigate();
  const [pickerOpen, setPickerOpen] = useState(false);
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebouncedValue(query, 200);
  const [error, setError] = useState<string | null>(null);

  const refs = useReferencedNotes(sourceType, sourceId);
  const addRef = useAddNoteReference();
  const removeRef = useRemoveNoteReference();
  const candidates = useKbNotes({ query: pickerOpen ? debouncedQuery.trim() || null : null });

  const linkedIds = new Set((refs.data ?? []).map((item) => item.note_id));

  const openNote = (noteId: string) => {
    navigate(`/kb?note=${noteId}&from=${encodeURIComponent(returnPath)}`);
  };

  const handleLink = async (noteId: string) => {
    try {
      setError(null);
      await addRef.mutateAsync({ sourceType, sourceId, noteId });
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleUnlink = async (noteId: string) => {
    try {
      setError(null);
      await removeRef.mutateAsync({ sourceType, sourceId, noteId });
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <section className="flex flex-col gap-2 rounded-lg border bg-card p-3.5">
      <div className="flex items-center justify-between gap-2">
        <h3 className="flex items-center gap-1.5 text-xs font-semibold">
          <Link2 className="size-3.5 text-muted-foreground" />
          {title}（{refs.data?.length ?? 0}）
        </h3>
        <Button type="button" variant="outline" size="xs" onClick={() => setPickerOpen(true)}>
          <Plus className="size-3" />
          引用笔记
        </Button>
      </div>

      {error !== null && <p className="text-xs text-destructive">{error}</p>}

      {(refs.data?.length ?? 0) === 0 ? (
        <p className="text-xs text-muted-foreground">
          暂未关联笔记。引用只保存关系，修改或移动原笔记后始终打开最新正文。
        </p>
      ) : (
        <ul className="divide-y rounded-md border bg-background">
          {refs.data?.map((item) => (
            <li key={item.note_id} className="flex items-center justify-between gap-2 px-3 py-2 text-xs">
              <button
                type="button"
                onClick={() => openNote(item.note_id)}
                className="flex min-w-0 flex-1 items-center gap-2 text-left hover:underline"
              >
                <BookOpen className="size-3.5 shrink-0 text-muted-foreground" />
                <span className="truncate font-medium">{item.title}</span>
                <span className="shrink-0 text-[11px] text-muted-foreground">
                  {item.folder_path}
                </span>
              </button>
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                title="移除引用（保留原笔记）"
                aria-label="移除引用"
                onClick={() => void handleUnlink(item.note_id)}
              >
                <Unlink className="size-3.5 text-muted-foreground hover:text-destructive" />
              </Button>
            </li>
          ))}
        </ul>
      )}

      <Dialog open={pickerOpen} onOpenChange={setPickerOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>搜索并引用已有笔记</DialogTitle>
            <DialogDescription>
              支持按标题、正文、技术或别名检索；不会复制正文或修改原笔记。
            </DialogDescription>
          </DialogHeader>
          <div className="relative">
            <Search className="pointer-events-none absolute top-2.5 left-2.5 size-3.5 text-muted-foreground" />
            <Input
              autoFocus
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="输入关键词或技术别名…"
              className="pl-8 text-xs"
            />
          </div>
          <div className="max-h-72 overflow-y-auto rounded-md border">
            {(candidates.data ?? [])
              .filter((note) => !(sourceType === "note" && note.id === sourceId))
              .map((note) => {
                const alreadyLinked = linkedIds.has(note.id);
                return (
                  <div
                    key={note.id}
                    className="flex items-center justify-between gap-2 border-b px-3 py-2 text-xs last:border-b-0"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate font-medium">{note.title}</p>
                      <p className="truncate text-[11px] text-muted-foreground">
                        {note.folder_path}
                      </p>
                    </div>
                    <Button
                      type="button"
                      variant={alreadyLinked ? "secondary" : "outline"}
                      size="xs"
                      disabled={alreadyLinked || addRef.isPending}
                      onClick={() => void handleLink(note.id)}
                    >
                      {alreadyLinked ? "已关联" : "关联"}
                    </Button>
                  </div>
                );
              })}
            {(candidates.data ?? []).filter(
              (note) => !(sourceType === "note" && note.id === sourceId),
            ).length === 0 && (
              <p className="p-4 text-center text-xs text-muted-foreground">
                未找到可引用的知识笔记。
              </p>
            )}
          </div>
        </DialogContent>
      </Dialog>
    </section>
  );
}
