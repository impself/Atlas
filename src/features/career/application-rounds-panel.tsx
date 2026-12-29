import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  BookOpen,
  FilePlus2,
  Link2,
  Plus,
  Search,
  Trash2,
  Unlink,
} from "lucide-react";
import type { InterviewRoundResult, JobInterviewRoundView } from "@/bindings";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { useKbNotes } from "@/features/kb/api";
import { useAutoSave } from "@/hooks/use-auto-save";
import { useDebouncedValue } from "@/hooks/use-debounced-value";
import { toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import {
  useBindRoundExistingNote,
  useCreateInterviewRound,
  useCreateRoundInterviewNote,
  useDeleteInterviewRound,
  useUnbindRoundNote,
  useUpdateInterviewRound,
} from "./api";
import {
  QUICK_ROUND_PRESETS,
  ROUND_RESULT_CLASSES,
  ROUND_RESULT_LABELS,
  ROUND_RESULT_ORDER,
} from "./career-labels";

interface ApplicationRoundsPanelProps {
  applicationId: string;
  rounds: JobInterviewRoundView[];
  onBeforeAction: () => Promise<void>;
}

/** 投递抽屉内的多轮面试时间线与知识库「面经」一键联动区。 */
export function ApplicationRoundsPanel({
  applicationId,
  rounds,
  onBeforeAction,
}: ApplicationRoundsPanelProps) {
  const navigate = useNavigate();
  const createRound = useCreateInterviewRound();
  const deleteRound = useDeleteInterviewRound();
  const createNote = useCreateRoundInterviewNote();
  const bindNote = useBindRoundExistingNote();
  const unbindNote = useUnbindRoundNote();

  const [customName, setCustomName] = useState("");
  const [pickerRoundId, setPickerRoundId] = useState<string | null>(null);
  const [noteQuery, setNoteQuery] = useState("");
  const debouncedQuery = useDebouncedValue(noteQuery, 200);
  const [error, setError] = useState<string | null>(null);

  const candidatesQuery = useKbNotes({
    query: pickerRoundId !== null ? debouncedQuery.trim() || null : null,
  });

  const returnPath = `/career?app=${applicationId}`;

  const handleAddRound = async (name: string) => {
    const trimmed = name.trim();
    if (!trimmed || createRound.isPending) {
      return;
    }
    try {
      setError(null);
      await onBeforeAction();
      await createRound.mutateAsync({
        application_id: applicationId,
        round_name: trimmed,
        result: "pending",
      });
      setCustomName("");
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleCreateNote = async (roundId: string) => {
    try {
      setError(null);
      await onBeforeAction();
      const note = await createNote.mutateAsync({ roundId, customTitle: null });
      navigate(`/kb?note=${note.id}&from=${encodeURIComponent(returnPath)}`);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleBindExisting = async (noteId: string) => {
    if (!pickerRoundId) {
      return;
    }
    try {
      setError(null);
      await bindNote.mutateAsync({ roundId: pickerRoundId, noteId });
      setPickerRoundId(null);
      setNoteQuery("");
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleUnbind = async (roundId: string) => {
    try {
      setError(null);
      await unbindNote.mutateAsync(roundId);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleDeleteRound = async (roundId: string) => {
    try {
      setError(null);
      await deleteRound.mutateAsync(roundId);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const openNote = async (noteId: string) => {
    await onBeforeAction();
    navigate(`/kb?note=${noteId}&from=${encodeURIComponent(returnPath)}`);
  };

  return (
    <section className="flex flex-col gap-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-xs font-semibold">面试轮次与面经</h3>
        <div className="flex flex-wrap items-center gap-1">
          {QUICK_ROUND_PRESETS.map((preset) => (
            <Button
              key={preset}
              type="button"
              size="xs"
              variant="outline"
              disabled={createRound.isPending}
              onClick={() => void handleAddRound(preset)}
            >
              <Plus className="size-3" />
              {preset}
            </Button>
          ))}
        </div>
      </div>

      <form
        onSubmit={(e) => {
          e.preventDefault();
          void handleAddRound(customName);
        }}
        className="flex items-center gap-1.5"
      >
        <Input
          value={customName}
          onChange={(e) => setCustomName(e.target.value)}
          placeholder="自定义轮次，例如：主管面、加面…"
          className="h-7 flex-1 text-xs"
        />
        <Button
          type="submit"
          size="xs"
          variant="secondary"
          disabled={customName.trim() === "" || createRound.isPending}
        >
          新增
        </Button>
      </form>

      {error !== null && (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      )}

      {rounds.length === 0 ? (
        <p className="rounded-md border border-dashed px-3 py-3 text-xs text-muted-foreground">
          暂未记录面试轮次。点击上方快捷按钮添加，并一键在知识库创建对应面经笔记。
        </p>
      ) : (
        <div className="flex flex-col gap-2">
          {rounds.map((round) => (
            <RoundItemCard
              key={round.id}
              round={round}
              busy={createNote.isPending || unbindNote.isPending || deleteRound.isPending}
              onCreateNote={() => void handleCreateNote(round.id)}
              onPickNote={() => {
                setNoteQuery("");
                setPickerRoundId(round.id);
              }}
              onOpenNote={(noteId) => void openNote(noteId)}
              onUnbindNote={() => void handleUnbind(round.id)}
              onDelete={() => void handleDeleteRound(round.id)}
            />
          ))}
        </div>
      )}

      <Dialog
        open={pickerRoundId !== null}
        onOpenChange={(next) => {
          if (!next) {
            setPickerRoundId(null);
          }
        }}
      >
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>关联已有知识库笔记</DialogTitle>
            <DialogDescription>
              绑定后会同步为当前投递关联的项目建立引用，不会复制或改动原笔记。
            </DialogDescription>
          </DialogHeader>
          <div className="relative">
            <Search className="pointer-events-none absolute top-2.5 left-2.5 size-3.5 text-muted-foreground" />
            <Input
              autoFocus
              value={noteQuery}
              onChange={(e) => setNoteQuery(e.target.value)}
              placeholder="输入笔记标题、正文关键词或技术标签…"
              className="pl-8 text-xs"
            />
          </div>
          <div className="max-h-72 overflow-y-auto rounded-md border">
            {(candidatesQuery.data ?? []).map((note) => (
              <div
                key={note.id}
                className="flex items-center justify-between gap-2 border-b px-3 py-2 text-xs last:border-b-0"
              >
                <div className="min-w-0 flex-1">
                  <p className="truncate font-medium">{note.title}</p>
                  <p className="truncate text-[11px] text-muted-foreground">{note.folder_path}</p>
                </div>
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  disabled={bindNote.isPending}
                  onClick={() => void handleBindExisting(note.id)}
                >
                  绑定
                </Button>
              </div>
            ))}
            {(candidatesQuery.data ?? []).length === 0 && (
              <p className="p-4 text-center text-xs text-muted-foreground">未找到匹配的笔记。</p>
            )}
          </div>
        </DialogContent>
      </Dialog>
    </section>
  );
}

interface RoundDraft {
  round_name: string;
  scheduled_at: string;
  result: InterviewRoundResult;
  summary: string;
}

function RoundItemCard({
  round,
  busy,
  onCreateNote,
  onPickNote,
  onOpenNote,
  onUnbindNote,
  onDelete,
}: {
  round: JobInterviewRoundView;
  busy: boolean;
  onCreateNote: () => void;
  onPickNote: () => void;
  onOpenNote: (noteId: string) => void;
  onUnbindNote: () => void;
  onDelete: () => void;
}) {
  const updateRound = useUpdateInterviewRound();
  const [draft, setDraft] = useState<RoundDraft>({
    round_name: round.round_name,
    scheduled_at: round.scheduled_at ?? "",
    result: round.result,
    summary: round.summary,
  });

  const onSave = useCallback(
    async (roundId: string, payload: RoundDraft) => {
      await updateRound.mutateAsync({
        id: roundId,
        input: {
          round_name: payload.round_name,
          scheduled_at: payload.scheduled_at,
          result: payload.result,
          summary: payload.summary,
        },
      });
    },
    [updateRound],
  );

  const autoSave = useAutoSave<RoundDraft>({
    dirtyKey: `interview-round:${round.id}`,
    onSave,
  });

  const lastSyncedRef = useRef(round.updated_at);
  useEffect(() => {
    if (lastSyncedRef.current !== round.updated_at && autoSave.saveState === "idle") {
      lastSyncedRef.current = round.updated_at;
      setDraft({
        round_name: round.round_name,
        scheduled_at: round.scheduled_at ?? "",
        result: round.result,
        summary: round.summary,
      });
    }
  }, [round, autoSave.saveState]);

  const patch = (partial: Partial<RoundDraft>) => {
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(round.id, next, null);
  };

  const linkedNoteId = round.note_id;

  return (
    <div className="flex flex-col gap-2 rounded-lg border bg-card p-3 text-xs">
      <div className="flex flex-wrap items-center gap-2">
        <Input
          aria-label="轮次名称"
          className="h-7 w-28 text-xs font-medium"
          value={draft.round_name}
          onChange={(e) => patch({ round_name: e.target.value })}
        />
        <Input
          aria-label="面试时间"
          className="h-7 w-40 text-xs"
          value={draft.scheduled_at}
          onChange={(e) => patch({ scheduled_at: e.target.value })}
          placeholder="例如：12-30 14:00"
        />
        <Select
          value={draft.result}
          onValueChange={(value) => patch({ result: value as InterviewRoundResult })}
        >
          <SelectTrigger
            aria-label={`${draft.round_name} 结果`}
            className={cn(
              "h-7 min-w-22 border px-2 text-[11px]",
              ROUND_RESULT_CLASSES[draft.result],
            )}
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {ROUND_RESULT_ORDER.map((res) => (
              <SelectItem key={res} value={res}>
                {ROUND_RESULT_LABELS[res]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          type="button"
          size="icon-xs"
          variant="ghost"
          aria-label={`删除轮次 ${round.round_name}`}
          disabled={busy}
          className="ml-auto text-muted-foreground hover:text-destructive"
          onClick={() => {
            autoSave.cancel();
            onDelete();
          }}
        >
          <Trash2 className="size-3" />
        </Button>
      </div>

      <Input
        aria-label="一句话简评"
        className="h-7 text-xs"
        value={draft.summary}
        onChange={(e) => patch({ summary: e.target.value })}
        placeholder="记录一句话简评或面试重点…"
      />

      <div className="flex flex-wrap items-center justify-between gap-2 border-t pt-2">
        {linkedNoteId ? (
          <>
            <button
              type="button"
              onClick={() => onOpenNote(linkedNoteId)}
              className="flex min-w-0 flex-1 items-center gap-1.5 text-left hover:underline"
            >
              <BookOpen className="size-3.5 shrink-0 text-primary" />
              <span className="truncate font-medium text-foreground">
                {round.note_title ?? "打开关联面经"}
              </span>
              {round.note_folder_path && (
                <span className="shrink-0 text-[11px] text-muted-foreground">
                  {round.note_folder_path}
                </span>
              )}
            </button>
            <Button
              type="button"
              size="xs"
              variant="ghost"
              disabled={busy}
              onClick={onUnbindNote}
            >
              <Unlink className="size-3" />
              解绑
            </Button>
          </>
        ) : (
          <div className="flex flex-wrap items-center gap-1.5">
            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={busy}
              onClick={() => {
                void autoSave.flushNow().then(onCreateNote);
              }}
            >
              <FilePlus2 className="size-3" />
              新建面经
            </Button>
            <Button type="button" size="xs" variant="ghost" disabled={busy} onClick={onPickNote}>
              <Link2 className="size-3" />
              关联已有笔记
            </Button>
          </div>
        )}
      </div>
    </div>
  );
}
