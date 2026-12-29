import { useState, type KeyboardEvent } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { BookmarkPlus, Loader2, NotebookPen, Send, Square, Trash2, X } from "lucide-react";
import { commands, type ChatMemoryKind, type SourceReference } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Textarea } from "@/components/ui/textarea";
import { useReadingTaskStore } from "@/features/reading/ai-api";
import { MarkdownViewer } from "@/features/reading/markdown-viewer";
import { callIpc, toIpcError } from "@/lib/ipc";
import { queryKeys } from "@/lib/query-keys";
import {
  useArticleChatMemories,
  useArticleChatTurns,
  useClearArticleChat,
  useDeleteChatMemory,
  useSaveChatMemory,
  useStartArticleChat,
} from "./api";

const MEMORY_LABELS: Record<ChatMemoryKind, string> = {
  note: "笔记",
  correction: "纠正回答",
  mastered: "已掌握",
};

export interface ActiveSelection {
  blockId: string;
  quote: string;
}

interface ArticleChatPanelProps {
  articleId: string;
  contentHash: string;
  selection: ActiveSelection | null;
  onClearSelection: () => void;
  onLocateReference: (ref: SourceReference) => void;
}

export function ArticleChatPanel({
  articleId,
  contentHash,
  selection,
  onClearSelection,
  onLocateReference,
}: ArticleChatPanelProps) {
  const qc = useQueryClient();
  const turns = useArticleChatTurns(articleId);
  const memories = useArticleChatMemories(articleId);
  const startChat = useStartArticleChat();
  const clearChat = useClearArticleChat(articleId);
  const saveMemory = useSaveChatMemory(articleId);
  const deleteMemory = useDeleteChatMemory(articleId);

  const tasks = useReadingTaskStore((s) => s.tasks);
  const streams = useReadingTaskStore((s) => s.streams);

  const [question, setQuestion] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [clearOpen, setClearOpen] = useState(false);
  const [memoryDraft, setMemoryDraft] = useState<{
    turnId: string;
    kind: ChatMemoryKind;
    content: string;
  } | null>(null);

  const versionTurns = (turns.data ?? []).filter((t) => t.content_hash === contentHash);
  const versionMemories = (memories.data ?? []).filter((m) => m.content_hash === contentHash);
  const activeTask = tasks.find(
    (t) =>
      t.article_id === articleId &&
      t.kind === "chat" &&
      (t.state === "queued" || t.state === "running" || t.state === "saving"),
  );
  const streamPreview = activeTask ? (streams[activeTask.id] ?? "") : "";

  const handleSend = async () => {
    const trimmed = question.trim();
    if (!trimmed || activeTask || startChat.isPending) {
      return;
    }
    setError(null);
    try {
      await startChat.mutateAsync({
        article_id: articleId,
        content_hash: contentHash,
        question: trimmed,
        selection_block_id: selection?.blockId ?? null,
        selection_quote: selection?.quote ?? null,
        analysis_id: null,
      });
      setQuestion("");
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void handleSend();
    }
  };

  const handleTurnToNote = async (turnId: string, q: string) => {
    setError(null);
    setNotice(null);
    try {
      await callIpc(() =>
        commands.createReadingNote({
          title: q.slice(0, 60) || "问答笔记",
          content_md: "",
          note_kind: "note",
          tags: [],
          source_article_id: articleId,
          source_block_id: null,
          source_excerpt: null,
          source_turn_id: turnId,
        }),
      );
      // 与阅读页「记阅读笔记」同理：笔记列表未挂载时需 refetchType "all" 才会立刻重取
      void qc.invalidateQueries({ queryKey: ["reading", "notes"], refetchType: "all" });
      void qc.invalidateQueries({
        queryKey: queryKeys.reading.profileStats(),
        refetchType: "all",
      });
      setNotice("已转存到阅读笔记");
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const handleSaveMemory = async () => {
    if (!memoryDraft || !memoryDraft.content.trim()) {
      return;
    }
    setError(null);
    try {
      await saveMemory.mutateAsync({
        article_id: articleId,
        content_hash: contentHash,
        source_turn_id: memoryDraft.turnId,
        kind: memoryDraft.kind,
        content: memoryDraft.content.trim(),
      });
      setMemoryDraft(null);
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center justify-between border-b px-4 py-2 text-xs">
        <span className="font-medium text-muted-foreground">当前版本问答 {versionTurns.length}</span>
        {versionTurns.length > 0 && (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="h-7 px-2 text-xs text-muted-foreground hover:text-destructive"
            onClick={() => setClearOpen(true)}
          >
            <Trash2 className="mr-1 size-3" />
            清空对话
          </Button>
        )}
      </div>

      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4 text-xs">
        {versionMemories.length > 0 && (
          <section className="space-y-1.5 rounded-md border bg-muted/25 p-2.5">
            <div className="font-medium text-muted-foreground">
              已保存记忆 {versionMemories.length}
            </div>
            {versionMemories.map((m) => (
              <div
                key={m.id}
                className="flex items-start justify-between gap-2 rounded bg-background px-2 py-1.5"
              >
                <div className="min-w-0 flex-1">
                  <Badge variant="outline" className="mr-1.5 text-[10px] font-normal">
                    {MEMORY_LABELS[m.kind]}
                  </Badge>
                  <span className="break-words">{m.content}</span>
                </div>
                <button
                  type="button"
                  aria-label="删除记忆"
                  onClick={() => void deleteMemory.mutateAsync(m.id)}
                >
                  <X className="size-3 text-muted-foreground hover:text-destructive" />
                </button>
              </div>
            ))}
          </section>
        )}

        {versionTurns.length === 0 && !activeTask ? (
          <p className="py-10 text-center text-muted-foreground">
            围绕当前文章提问，可在正文中先选中一段文字
          </p>
        ) : (
          versionTurns.map((turn) => (
            <div key={turn.id} className="space-y-2 rounded-lg border bg-card p-3">
              <div className="font-medium text-foreground">{turn.question}</div>
              {turn.selection_quote && (
                <blockquote className="border-l-2 border-primary/40 pl-2 text-[11px] text-muted-foreground">
                  {turn.selection_quote}
                </blockquote>
              )}
              <MarkdownViewer markdown={turn.markdown} fontSize="sm" />
              {turn.references.length > 0 && (
                <div className="space-y-1 border-t pt-2">
                  {turn.references.map((ref, idx) => (
                    <button
                      key={`${ref.blockId}-${idx}`}
                      type="button"
                      onClick={() => onLocateReference(ref)}
                      className="block w-full rounded bg-muted/40 px-2 py-1 text-left text-[11px] hover:bg-accent"
                    >
                      <span className="font-medium">依据 {idx + 1}：</span>
                      <span className="text-muted-foreground">{ref.quote}</span>
                    </button>
                  ))}
                </div>
              )}
              <div className="flex flex-wrap items-center justify-between gap-2 pt-1 text-[11px] text-muted-foreground">
                <span>
                  输入 {turn.context_usage.input_characters} 字符 · 原文{" "}
                  {turn.context_usage.source_blocks} 段
                </span>
                <div className="flex flex-wrap items-center gap-1">
                  <button
                    type="button"
                    onClick={() => void handleTurnToNote(turn.id, turn.question)}
                    className="flex items-center gap-0.5 rounded border px-1.5 py-0.5 hover:bg-muted"
                  >
                    <NotebookPen className="size-3" />
                    <span>转存笔记</span>
                  </button>
                  {(["note", "correction", "mastered"] as const).map((kind) => (
                    <button
                      key={kind}
                      type="button"
                      onClick={() =>
                        setMemoryDraft({
                          turnId: turn.id,
                          kind,
                          content: kind === "correction" ? "" : turn.question,
                        })
                      }
                      className="flex items-center gap-0.5 rounded border px-1.5 py-0.5 hover:bg-muted"
                    >
                      <BookmarkPlus className="size-3" />
                      <span>{MEMORY_LABELS[kind]}</span>
                    </button>
                  ))}
                </div>
              </div>

              {memoryDraft?.turnId === turn.id && (
                <div className="space-y-1.5 rounded-md border bg-muted/30 p-2">
                  <div className="font-medium">
                    保存为{MEMORY_LABELS[memoryDraft.kind]}
                  </div>
                  <Textarea
                    value={memoryDraft.content}
                    onChange={(e) =>
                      setMemoryDraft({ ...memoryDraft, content: e.target.value })
                    }
                    rows={2}
                    placeholder="填写记忆内容"
                    className="text-xs"
                  />
                  <div className="flex justify-end gap-1.5">
                    <Button
                      type="button"
                      size="sm"
                      variant="ghost"
                      className="h-6 px-2 text-xs"
                      onClick={() => setMemoryDraft(null)}
                    >
                      取消
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      className="h-6 px-2 text-xs"
                      onClick={() => void handleSaveMemory()}
                    >
                      保存
                    </Button>
                  </div>
                </div>
              )}
            </div>
          ))
        )}

        {activeTask && (
          <div className="rounded-lg border bg-muted/30 p-3">
            <div className="flex items-center justify-between gap-2">
              <span className="flex items-center gap-1.5 font-medium">
                <Loader2 className="size-3.5 animate-spin text-primary" />
                {activeTask.message}
              </span>
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="h-6 px-2 text-xs"
                onClick={() => void callIpc(() => commands.cancelReadingTask(activeTask.id))}
              >
                <Square className="mr-1 size-3" />
                停止
              </Button>
            </div>
            {streamPreview && (
              <pre className="mt-2 max-h-24 overflow-y-auto rounded bg-background/80 p-2 font-mono text-[11px] whitespace-pre-wrap text-muted-foreground">
                {streamPreview}
              </pre>
            )}
          </div>
        )}
      </div>

      <div className="space-y-2 border-t p-3">
        {selection && (
          <div className="flex items-start gap-2 rounded bg-muted/50 px-2 py-1.5 text-[11px]">
            <span className="min-w-0 flex-1 truncate text-muted-foreground">
              已选片段：{selection.quote}
            </span>
            <button type="button" onClick={onClearSelection} aria-label="移除选文">
              <X className="size-3" />
            </button>
          </div>
        )}
        {error && <p className="text-xs text-destructive">{error}</p>}
        {notice && <p className="text-xs text-muted-foreground">{notice}</p>}
        <div className="flex gap-2">
          <Textarea
            value={question}
            onChange={(e) => setQuestion(e.target.value)}
            onKeyDown={handleKeyDown}
            rows={2}
            placeholder="输入问题，按 Ctrl+Enter 发送"
            className="min-h-14 flex-1 text-xs"
          />
          <Button
            type="button"
            size="icon"
            disabled={!question.trim() || Boolean(activeTask) || startChat.isPending}
            onClick={() => void handleSend()}
            aria-label="发送问题"
          >
            <Send className="size-4" />
          </Button>
        </div>
      </div>

      <ConfirmDialog
        open={clearOpen}
        onOpenChange={setClearOpen}
        title="清空当前文章对话"
        description="会同步删除当前文章关联的问答记忆，已转存的知识库笔记会保留。"
        confirmLabel="确认清空"
        destructive
        pending={clearChat.isPending}
        onConfirm={async () => {
          await clearChat.mutateAsync();
          setClearOpen(false);
        }}
      />
    </div>
  );
}
