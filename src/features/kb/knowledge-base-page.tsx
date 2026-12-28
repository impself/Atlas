import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  ArrowLeft,
  BookOpen,
  Download,
  FilePlus2,
  FolderInput,
  FolderOutput,
  Search,
  Star,
  Trash2,
  Upload,
} from "lucide-react";
import { commands, type KbImportResult, type KbNote, type KbNoteFilter } from "@/bindings";
import { MarkdownEditor } from "@/components/editor/markdown-editor";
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
import { trackSpotlightPointer } from "@/components/ui/spotlight-card";
import { NoteAiButton } from "@/features/ai/ai-assist-triggers";
import { NoteBacklinksPanel } from "@/features/links/note-backlinks-panel";
import { useSkills } from "@/features/skills/api";
import { useAutoSave } from "@/hooks/use-auto-save";
import { useDebouncedValue } from "@/hooks/use-debounced-value";
import { callIpc, toIpcError } from "@/lib/ipc";
import { formatShortDate, SELECT_CLASS } from "@/lib/labels";
import { cn } from "@/lib/utils";
import {
  exportKbFolderMarkdown,
  exportKbNoteMarkdown,
  useCreateKbNote,
  useDeleteKbNote,
  useImportKbMarkdownDir,
  useImportKbMarkdownFile,
  useKbFolders,
  useKbNoteDetail,
  useKbNotes,
  useMarkKbNoteAccessed,
  useUpdateKbNote,
} from "./api";
import { KB_DRAG_NOTE, KbFolderTree, type KbScope } from "./kb-folder-tree";
import { KB_NOTE_TEMPLATES, type KbNoteTemplate } from "./templates";

interface NoteDraft {
  title: string;
  folder_id: string;
  content_md: string;
  skill_ids: string[];
}

function toNoteDraft(note: KbNote): NoteDraft {
  return {
    title: note.title,
    folder_id: note.folder_id ?? "",
    content_md: note.content_md,
    skill_ids: note.skills.map((s) => s.skill_id),
  };
}

/** 个人知识库工作台（阶段 B）：三栏布局、目录拖放、模板新建、技术标签、收藏/最近与 Markdown 导入导出。 */
export function KnowledgeBasePage() {
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const urlNoteId = searchParams.get("note") ?? "";
  const returnTo = searchParams.get("from");

  const foldersQuery = useKbFolders();
  const skillsQuery = useSkills();
  const folders = useMemo(() => foldersQuery.data ?? [], [foldersQuery.data]);

  const [scope, setScope] = useState<KbScope>({ kind: "all" });
  const [searchText, setSearchText] = useState("");
  const debouncedSearch = useDebouncedValue(searchText, 200);
  const [skillFilter, setSkillFilter] = useState("");
  const [activeNoteId, setActiveNoteId] = useState<string>(urlNoteId);
  const [draft, setDraft] = useState<NoteDraft | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);
  const [templateMenuOpen, setTemplateMenuOpen] = useState(false);
  const [confirmDeleteNote, setConfirmDeleteNote] = useState(false);
  const [importResult, setImportResult] = useState<KbImportResult | null>(null);

  const createNote = useCreateKbNote();
  const updateNote = useUpdateKbNote();
  const deleteNote = useDeleteKbNote();
  const markAccessed = useMarkKbNoteAccessed();
  const importFile = useImportKbMarkdownFile();
  const importDir = useImportKbMarkdownDir();

  useEffect(() => {
    if (urlNoteId && urlNoteId !== activeNoteId) {
      setActiveNoteId(urlNoteId);
    }
  }, [urlNoteId, activeNoteId]);

  const listFilter: KbNoteFilter = useMemo(() => {
    const base: KbNoteFilter = {
      query: debouncedSearch.trim() || null,
      skill_id: skillFilter || null,
    };
    switch (scope.kind) {
      case "root":
        return { ...base, root_only: true };
      case "favorites":
        return { ...base, favorite_only: true };
      case "recent_accessed":
        return { ...base, sort: "accessed_desc" };
      case "recent_updated":
        return { ...base, sort: "updated_desc" };
      case "folder":
        return { ...base, folder_id: scope.folderId };
      case "all":
      default:
        return base;
    }
  }, [scope, debouncedSearch, skillFilter]);

  const notesQuery = useKbNotes(listFilter);
  const noteDetailQuery = useKbNoteDetail(activeNoteId);
  const activeNote = noteDetailQuery.data ?? null;

  const onSaveNote = useCallback(
    async (entityId: string, payload: NoteDraft) => {
      await updateNote.mutateAsync({
        id: entityId,
        input: {
          title: payload.title,
          folder_id: payload.folder_id,
          content_md: payload.content_md,
          skill_ids: payload.skill_ids,
        },
      });
    },
    [updateNote],
  );

  const autoSave = useAutoSave<NoteDraft>({
    dirtyKey: activeNote ? `note:${activeNote.id}` : "note:none",
    onSave: onSaveNote,
  });

  const hydratedIdRef = useRef<string | null>(null);
  const lastAccessedIdRef = useRef<string | null>(null);
  const markAccessedRef = useRef(markAccessed.mutate);
  useEffect(() => {
    markAccessedRef.current = markAccessed.mutate;
  }, [markAccessed.mutate]);

  useEffect(() => {
    if (!activeNote) {
      hydratedIdRef.current = null;
      setDraft(null);
      return;
    }
    if (hydratedIdRef.current !== activeNote.id) {
      hydratedIdRef.current = activeNote.id;
      setDraft(toNoteDraft(activeNote));
      setActionError(null);
      if (lastAccessedIdRef.current !== activeNote.id) {
        lastAccessedIdRef.current = activeNote.id;
        markAccessedRef.current(activeNote.id);
      }
    }
  }, [activeNote]);

  const selectNote = (id: string) => {
    setActiveNoteId(id);
    const next = new URLSearchParams(searchParams);
    next.set("note", id);
    setSearchParams(next, { replace: true });
  };

  const patch = (partial: Partial<NoteDraft>) => {
    if (!activeNote || !draft) return;
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(activeNote.id, next);
  };

  const currentFolderId = scope.kind === "folder" ? scope.folderId : null;

  const handleCreateFromTemplate = async (template: KbNoteTemplate) => {
    setTemplateMenuOpen(false);
    try {
      setActionError(null);
      const created = await createNote.mutateAsync({
        folder_id: currentFolderId,
        title: template.defaultTitle,
        content_md: template.contentMd,
        skill_ids: skillFilter ? [skillFilter] : [],
      });
      selectNote(created.id);
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleMoveNoteToFolder = async (noteId: string, targetFolderId: string) => {
    try {
      setActionError(null);
      if (hydratedIdRef.current === noteId) {
        await autoSave.flushNow();
      }
      const updated = await updateNote.mutateAsync({
        id: noteId,
        input: { folder_id: targetFolderId },
      });
      if (hydratedIdRef.current === updated.id) {
        setDraft((prev) => (prev ? { ...prev, folder_id: updated.folder_id ?? "" } : null));
      }
      setStatusNotice(`已移动“${updated.title}”至 ${updated.folder_path}`);
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleToggleFavorite = () => {
    if (!activeNote) return;
    setActionError(null);
    updateNote.mutate(
      { id: activeNote.id, input: { is_favorite: !activeNote.is_favorite } },
      {
        onError: (err) => setActionError(toIpcError(err).message),
      },
    );
  };

  const handleDeleteNote = async () => {
    if (!activeNote) return;
    try {
      setActionError(null);
      const deletingId = activeNote.id;
      await deleteNote.mutateAsync(deletingId);
      autoSave.cancel();
      setConfirmDeleteNote(false);
      setActiveNoteId("");
      const next = new URLSearchParams(searchParams);
      next.delete("note");
      setSearchParams(next, { replace: true });
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleImportFile = async () => {
    try {
      setActionError(null);
      const picked = await openDialog({
        multiple: false,
        filters: [{ name: "Markdown", extensions: ["md", "markdown"] }],
      });
      if (typeof picked !== "string") return;
      const result = await importFile.mutateAsync({
        filePath: picked,
        targetFolderId: currentFolderId,
      });
      setImportResult(result);
      if (result.created_note_ids[0]) {
        selectNote(result.created_note_ids[0]);
      }
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleImportDir = async () => {
    try {
      setActionError(null);
      const picked = await openDialog({ directory: true, multiple: false });
      if (typeof picked !== "string") return;
      const result = await importDir.mutateAsync({
        dirPath: picked,
        targetFolderId: currentFolderId,
      });
      setImportResult(result);
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleExportCurrentNote = async () => {
    if (!activeNote) return;
    const noteId = activeNote.id;
    try {
      setActionError(null);
      await autoSave.flushNow();
      const fresh = await callIpc(() => commands.getKbNote(noteId));
      const hasImages = fresh.content_md.includes("assets/");
      if (hasImages) {
        const dir = await openDialog({ directory: true, multiple: false });
        if (typeof dir !== "string") return;
        const res = await exportKbNoteMarkdown(noteId, dir, true);
        setStatusNotice(`已导出（含 ${res.copied_assets} 张图片）至：${res.output_path}`);
      } else {
        const dest = await saveDialog({
          defaultPath: `${fresh.title}.md`,
          filters: [{ name: "Markdown", extensions: ["md"] }],
        });
        if (!dest) return;
        const res = await exportKbNoteMarkdown(noteId, dest, false);
        setStatusNotice(`已导出至：${res.output_path}`);
      }
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const handleExportCurrentFolder = async () => {
    try {
      setActionError(null);
      await autoSave.flushNow();
      const dir = await openDialog({ directory: true, multiple: false });
      if (typeof dir !== "string") return;
      const res = await exportKbFolderMarkdown(currentFolderId, dir);
      setStatusNotice(
        `已导出 ${res.exported_count} 篇笔记（含 ${res.copied_assets} 张图片）至：${res.output_path}`,
      );
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const notes = notesQuery.data ?? [];
  const scopeTitle = useMemo(() => {
    switch (scope.kind) {
      case "all":
        return "全部笔记";
      case "root":
        return "根目录笔记";
      case "favorites":
        return "我的收藏";
      case "recent_accessed":
        return "最近访问";
      case "recent_updated":
        return "最近编辑";
      case "folder":
        return folders.find((f) => f.id === scope.folderId)?.name ?? "目录";
    }
  }, [folders, scope]);

  const folderOptions = useMemo(() => {
    const byId = new Map(folders.map((f) => [f.id, f]));
    const buildPath = (folder: { id: string; parent_id?: string | null; name: string }): string => {
      const parts = [folder.name];
      let cur = folder.parent_id ?? null;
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
    return folders
      .map((f) => ({ id: f.id, label: buildPath(f) }))
      .sort((a, b) => a.label.localeCompare(b.label, "zh-CN"));
  }, [folders]);

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      <KbFolderTree
        folders={folders}
        scope={scope}
        onSelectScope={setScope}
        onMoveNoteToFolder={handleMoveNoteToFolder}
        onActionError={setActionError}
      />

      <section className="flex w-72 shrink-0 flex-col border-r bg-background">
        <div className="flex h-12 items-center justify-between gap-2 border-b px-3">
          <h1 className="truncate text-sm font-semibold">{scopeTitle}</h1>
          <div className="flex items-center gap-1">
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              title="导入单篇 Markdown"
              aria-label="导入单篇 Markdown"
              onClick={() => void handleImportFile()}
            >
              <Upload className="size-3.5" />
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              title="导入 Markdown 目录"
              aria-label="导入 Markdown 目录"
              onClick={() => void handleImportDir()}
            >
              <FolderInput className="size-3.5" />
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              title={
                scope.kind === "folder" ? "导出当前目录（含图片）" : "导出全部知识库（含图片）"
              }
              aria-label={scope.kind === "folder" ? "导出当前目录" : "导出全部知识库"}
              onClick={() => void handleExportCurrentFolder()}
            >
              <FolderOutput className="size-3.5" />
            </Button>
            <Button
              type="button"
              size="icon-xs"
              data-quick-create
              title="新建笔记（Ctrl/Cmd + N）"
              aria-label="新建笔记"
              onClick={() => setTemplateMenuOpen(true)}
            >
              <FilePlus2 className="size-3.5" />
            </Button>
          </div>
        </div>

        <div className="flex flex-col gap-2 border-b p-2.5">
          <div className="relative">
            <Search className="pointer-events-none absolute top-2 left-2.5 size-3.5 text-muted-foreground" />
            <Input
              value={searchText}
              onChange={(e) => setSearchText(e.target.value)}
              placeholder="搜索标题、正文、技术或别名…"
              className="h-8 pl-8 text-xs"
            />
          </div>
          <select
            aria-label="按技术筛选笔记"
            className={cn(SELECT_CLASS, "w-full")}
            value={skillFilter}
            onChange={(e) => setSkillFilter(e.target.value)}
          >
            <option value="">全部技术标签</option>
            {skillsQuery.data?.map((item) => (
              <option key={item.skill.id} value={item.skill.id}>
                {item.skill.name}
              </option>
            ))}
          </select>
        </div>

        <div className="flex min-h-0 flex-1 flex-col divide-y overflow-y-auto">
          {notes.length === 0 ? (
            <div className="flex flex-col items-center gap-2 p-6 text-center text-xs text-muted-foreground">
              <BookOpen className="size-6 opacity-60" />
              <p>当前筛选下暂无笔记</p>
              <Button variant="outline" size="xs" onClick={() => setTemplateMenuOpen(true)}>
                新建第一篇笔记
              </Button>
            </div>
          ) : (
            notes.map((note) => {
              const selected = note.id === activeNoteId;
              return (
                <button
                  key={note.id}
                  type="button"
                  draggable
                  onDragStart={(e) => {
                    e.dataTransfer.setData(KB_DRAG_NOTE, note.id);
                    e.dataTransfer.effectAllowed = "move";
                  }}
                  onClick={() => selectNote(note.id)}
                  className={cn(
                    "flex w-full flex-col gap-1 px-3 py-2.5 text-left transition-colors hover:bg-muted/50",
                    selected && "bg-accent/70",
                  )}
                >
                  <div className="flex items-center gap-1.5">
                    {note.is_favorite && (
                      <Star className="size-3 shrink-0 fill-amber-400 text-amber-500" />
                    )}
                    <span className="truncate text-xs font-medium">{note.title}</span>
                  </div>
                  <div className="flex items-center justify-between gap-2 text-[10px] text-muted-foreground">
                    <span className="truncate">{note.folder_path}</span>
                    <span className="shrink-0">{formatShortDate(note.updated_at)}</span>
                  </div>
                  {note.skills.length > 0 && (
                    <div className="flex flex-wrap gap-1 pt-0.5">
                      {note.skills.slice(0, 3).map((s) => (
                        <Badge key={s.skill_id} variant="secondary" className="px-1.5 py-0 text-[10px]">
                          {s.name}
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
        {statusNotice !== null && (
          <div className="flex items-center justify-between border-b bg-emerald-500/10 px-4 py-1.5 text-xs text-emerald-700 dark:text-emerald-300">
            <span className="truncate">{statusNotice}</span>
            <button
              type="button"
              className="ml-2 shrink-0 underline"
              onClick={() => setStatusNotice(null)}
            >
              关闭
            </button>
          </div>
        )}

        {activeNote && draft && hydratedIdRef.current === activeNote.id ? (
          <>
            <header className="flex flex-wrap items-center gap-2 border-b px-5 py-2.5">
              {returnTo && (
                <Button
                  type="button"
                  variant="ghost"
                  size="xs"
                  onClick={() => navigate(returnTo)}
                >
                  <ArrowLeft className="size-3.5" />
                  返回来源
                </Button>
              )}
              <Input
                aria-label="笔记标题"
                value={draft.title}
                onChange={(e) => patch({ title: e.target.value })}
                className="h-8 min-w-48 flex-1 border-transparent px-1 text-base font-semibold shadow-none hover:border-input focus-visible:border-ring"
              />
              <SaveIndicator state={autoSave.saveState} error={autoSave.saveError} />
              <Button
                type="button"
                variant={activeNote.is_favorite ? "secondary" : "ghost"}
                size="icon-sm"
                title={activeNote.is_favorite ? "取消收藏" : "收藏笔记"}
                aria-label={activeNote.is_favorite ? "取消收藏" : "收藏笔记"}
                onClick={handleToggleFavorite}
              >
                <Star
                  className={cn(
                    "size-4",
                    activeNote.is_favorite && "fill-amber-400 text-amber-500",
                  )}
                />
              </Button>
              <NoteAiButton
                noteId={activeNote.id}
                onBeforeRun={() => autoSave.flushNow()}
                onAppendSummary={(block) =>
                  patch({
                    content_md: draft.content_md.trim()
                      ? `${draft.content_md.trim()}\n\n${block}\n`
                      : `${block}\n`,
                  })
                }
                onApplySkillIds={(ids) =>
                  patch({ skill_ids: Array.from(new Set([...draft.skill_ids, ...ids])) })
                }
              />
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => void handleExportCurrentNote()}
              >
                <Download className="size-3.5" />
                导出
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                title="删除笔记"
                aria-label="删除笔记"
                onClick={() => setConfirmDeleteNote(true)}
              >
                <Trash2 className="size-4 text-muted-foreground hover:text-destructive" />
              </Button>
            </header>

            <div className="flex flex-wrap items-center gap-3 border-b bg-muted/20 px-5 py-2 text-xs">
              <div className="flex items-center gap-1.5">
                <span className="text-muted-foreground">目录：</span>
                <select
                  aria-label="所属目录"
                  className={cn(SELECT_CLASS, "h-7")}
                  value={draft.folder_id}
                  onChange={(e) => patch({ folder_id: e.target.value })}
                >
                  <option value="">根目录</option>
                  {folderOptions.map((opt) => (
                    <option key={opt.id} value={opt.id}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>
              <div className="flex flex-wrap items-center gap-1">
                <span className="text-muted-foreground">技术标签：</span>
                {skillsQuery.data?.map((item) => {
                  const active = draft.skill_ids.includes(item.skill.id);
                  return (
                    <button
                      key={item.skill.id}
                      type="button"
                      onClick={() => {
                        const skill_ids = active
                          ? draft.skill_ids.filter((id) => id !== item.skill.id)
                          : [...draft.skill_ids, item.skill.id];
                        patch({ skill_ids });
                      }}
                      className={cn(
                        "rounded-full border px-2 py-0.5 text-[11px] transition-colors",
                        active
                          ? "border-primary bg-primary text-primary-foreground"
                          : "bg-background text-muted-foreground hover:text-foreground",
                      )}
                    >
                      {item.skill.name}
                    </button>
                  );
                })}
                {(skillsQuery.data?.length ?? 0) === 0 && (
                  <span className="text-[11px] text-muted-foreground">可在「技术栈词典」添加</span>
                )}
              </div>
              <span className="ml-auto text-[11px] text-muted-foreground">
                更新于 {formatShortDate(activeNote.updated_at)}
              </span>
            </div>

            <div className="flex min-h-0 flex-1 flex-col overflow-hidden p-4">
              <MarkdownEditor
                docKey={`note:${activeNote.id}`}
                value={draft.content_md}
                onChange={(content_md) => patch({ content_md })}
                placeholder="记录长期技术原理、源码笔记或面试专题；支持表格、代码块、图片粘贴与长文目录…"
                enableToc
                className="min-h-0 flex-1"
              />
            </div>

            <NoteBacklinksPanel noteId={activeNote.id} />
          </>
        ) : (
          <div className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center text-muted-foreground">
            <BookOpen className="size-10 opacity-50" />
            <div className="space-y-1">
              <p className="text-sm font-medium text-foreground">个人知识库</p>
              <p className="text-xs">
                独立于项目档案存储长期技术文档。选择左侧笔记开始编辑，或从模板新建、导入本地 Markdown 目录。
              </p>
            </div>
            <div className="flex flex-wrap justify-center gap-2 pt-1">
              <Button size="sm" onClick={() => setTemplateMenuOpen(true)}>
                <FilePlus2 className="size-3.5" />
                新建笔记
              </Button>
              <Button variant="outline" size="sm" onClick={() => void handleImportDir()}>
                <FolderInput className="size-3.5" />
                导入 Markdown 目录
              </Button>
            </div>
          </div>
        )}
      </section>

      <Dialog open={templateMenuOpen} onOpenChange={setTemplateMenuOpen}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>选择新建笔记模板</DialogTitle>
            <DialogDescription>
              模板仅填充初始 Markdown 正文，不增加额外元数据，创建后可自由编辑。
            </DialogDescription>
          </DialogHeader>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {KB_NOTE_TEMPLATES.map((tpl) => (
              <button
                key={tpl.id}
                type="button"
                onClick={() => void handleCreateFromTemplate(tpl)}
                onPointerMove={trackSpotlightPointer}
                className="atlas-spotlight flex flex-col gap-1 rounded-lg border bg-card p-3 text-left transition-colors duration-200 hover:bg-accent/35"
              >
                <span className="text-sm font-medium">{tpl.label}</span>
                <span className="text-xs text-muted-foreground">{tpl.description}</span>
              </button>
            ))}
          </div>
        </DialogContent>
      </Dialog>

      <Dialog open={importResult !== null} onOpenChange={(open) => !open && setImportResult(null)}>
        <DialogContent className="max-w-lg">
          <DialogHeader>
            <DialogTitle>Markdown 导入结果</DialogTitle>
            <DialogDescription>
              已成功导入 {importResult?.imported_count ?? 0} 篇笔记，原始文件保持不变。
            </DialogDescription>
          </DialogHeader>
          <div className="flex max-h-72 flex-col gap-3 overflow-y-auto text-xs">
            {(importResult?.renamed_files.length ?? 0) > 0 && (
              <div>
                <p className="font-medium">重名自动改名（{importResult?.renamed_files.length}）</p>
                <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                  {importResult?.renamed_files.map((item) => <li key={item}>{item}</li>)}
                </ul>
              </div>
            )}
            {(importResult?.missing_images.length ?? 0) > 0 && (
              <div>
                <p className="font-medium text-amber-600 dark:text-amber-400">
                  缺失图片（已保留原引用，{importResult?.missing_images.length}）
                </p>
                <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                  {importResult?.missing_images.map((item) => <li key={item}>{item}</li>)}
                </ul>
              </div>
            )}
            {(importResult?.skipped_files.length ?? 0) > 0 && (
              <div>
                <p className="font-medium text-muted-foreground">
                  未读取 / 跳过文件（{importResult?.skipped_files.length}）
                </p>
                <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                  {importResult?.skipped_files.map((item) => <li key={item}>{item}</li>)}
                </ul>
              </div>
            )}
            {importResult &&
              importResult.renamed_files.length === 0 &&
              importResult.missing_images.length === 0 &&
              importResult.skipped_files.length === 0 && (
                <p className="text-muted-foreground">全部文件与相对路径图片均无冲突导入。</p>
              )}
          </div>
          <DialogFooter>
            <Button size="sm" onClick={() => setImportResult(null)}>
              知道了
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={confirmDeleteNote}
        onOpenChange={setConfirmDeleteNote}
        title="删除笔记"
        description={`确认删除“${activeNote?.title ?? ""}”？删除后将同步清理全文索引与关联关系，无法恢复。`}
        confirmLabel="删除"
        destructive
        pending={deleteNote.isPending}
        onConfirm={handleDeleteNote}
      />
    </div>
  );
}
