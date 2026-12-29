import { useCallback, useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ChevronDown, ChevronRight, ExternalLink, Trash2 } from "lucide-react";
import type { JobApplicationDetail, JobApplicationStatus } from "@/bindings";
import { MarkdownEditor } from "@/components/editor/markdown-editor";
import { SaveIndicator } from "@/components/save-indicator";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { useAutoSave } from "@/hooks/use-auto-save";
import { toIpcError } from "@/lib/ipc";
import {
  useDeleteJobApplication,
  useJobApplicationDetail,
  useUpdateJobApplication,
} from "./api";
import { ApplicationProjectsPanel } from "./application-projects-panel";
import { ApplicationRoundsPanel } from "./application-rounds-panel";
import {
  isSafeExternalUrl,
  JOB_STATUS_LABELS,
  JOB_STATUS_ORDER,
} from "./career-labels";

interface ApplicationDraft {
  company: string;
  role_title: string;
  city: string;
  channel: string;
  job_url: string;
  resume_note: string;
  status: JobApplicationStatus;
  applied_on: string;
  jd_md: string;
  notes_md: string;
}

function toDraft(detail: JobApplicationDetail): ApplicationDraft {
  return {
    company: detail.company,
    role_title: detail.role_title,
    city: detail.city,
    channel: detail.channel,
    job_url: detail.job_url,
    resume_note: detail.resume_note,
    status: detail.status,
    applied_on: detail.applied_on ?? "",
    jd_md: detail.jd_md,
    notes_md: detail.notes_md,
  };
}

interface ApplicationDrawerProps {
  applicationId: string | null;
  onOpenChange: (open: boolean) => void;
}

/** 投递详情作战抽屉：三层防丢自动保存、关联项目话术核对与按 JD 改写、多轮面试与面经串联。 */
export function ApplicationDrawer({ applicationId, onOpenChange }: ApplicationDrawerProps) {
  const detailQuery = useJobApplicationDetail(applicationId ?? "");
  const detail = detailQuery.data ?? null;
  const updateApp = useUpdateJobApplication();
  const deleteApp = useDeleteJobApplication();

  const [draft, setDraft] = useState<ApplicationDraft | null>(null);
  const [showJd, setShowJd] = useState(false);
  const [showNotes, setShowNotes] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  const onSave = useCallback(
    async (entityId: string, payload: ApplicationDraft) => {
      await updateApp.mutateAsync({
        id: entityId,
        input: {
          company: payload.company,
          role_title: payload.role_title,
          city: payload.city,
          channel: payload.channel,
          job_url: payload.job_url,
          resume_note: payload.resume_note,
          status: payload.status,
          applied_on: payload.applied_on,
          jd_md: payload.jd_md,
          notes_md: payload.notes_md,
        },
      });
    },
    [updateApp],
  );

  const autoSave = useAutoSave<ApplicationDraft>({
    dirtyKey: detail ? `job-application:${detail.id}` : "job-application:none",
    onSave,
  });

  const hydratedIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (!detail) {
      hydratedIdRef.current = null;
      setDraft(null);
      return;
    }
    if (hydratedIdRef.current !== detail.id) {
      hydratedIdRef.current = detail.id;
      const next = toDraft(detail);
      setDraft(next);
      setShowJd(next.jd_md.trim() !== "");
      setShowNotes(next.notes_md.trim() !== "");
      setActionError(null);
    }
  }, [detail]);

  const patch = (partial: Partial<ApplicationDraft>) => {
    if (!detail || !draft) {
      return;
    }
    const next = { ...draft, ...partial };
    setDraft(next);
    autoSave.schedule(detail.id, next, null);
  };

  const handleDelete = async () => {
    if (!detail) {
      return;
    }
    try {
      setActionError(null);
      autoSave.cancel();
      await deleteApp.mutateAsync(detail.id);
      setConfirmDelete(false);
      onOpenChange(false);
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  return (
    <>
      <Sheet open={applicationId !== null} onOpenChange={onOpenChange}>
        <SheetContent className="max-w-2xl">
          {detail && draft && hydratedIdRef.current === detail.id ? (
            <>
              <SheetHeader>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <SheetTitle className="truncate">
                      {draft.company || "未命名公司"}
                    </SheetTitle>
                    <SaveIndicator state={autoSave.saveState} error={autoSave.saveError} />
                  </div>
                  <div className="flex items-center gap-1.5">
                    {isSafeExternalUrl(draft.job_url) && (
                      <Button
                        type="button"
                        size="xs"
                        variant="outline"
                        onClick={() => void openUrl(draft.job_url.trim())}
                      >
                        <ExternalLink className="size-3" />
                        岗位链接
                      </Button>
                    )}
                    <Button
                      type="button"
                      size="icon-xs"
                      variant="ghost"
                      aria-label="删除投递记录"
                      className="text-muted-foreground hover:text-destructive"
                      onClick={() => setConfirmDelete(true)}
                    >
                      <Trash2 className="size-3.5" />
                    </Button>
                  </div>
                </div>
                <SheetDescription>{draft.role_title || "补充岗位信息"}</SheetDescription>
              </SheetHeader>

              <div className="flex flex-1 flex-col gap-5 overflow-y-auto px-5 py-4 text-xs">
                {actionError !== null && (
                  <p role="alert" className="text-xs text-destructive">
                    {actionError}
                  </p>
                )}

                <section className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div className="flex flex-col gap-1">
                    <Label htmlFor="app-company">公司名称</Label>
                    <Input
                      id="app-company"
                      className="h-8 text-xs"
                      value={draft.company}
                      onChange={(e) => patch({ company: e.target.value })}
                    />
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label htmlFor="app-role">岗位名称</Label>
                    <Input
                      id="app-role"
                      className="h-8 text-xs"
                      value={draft.role_title}
                      onChange={(e) => patch({ role_title: e.target.value })}
                    />
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label>当前状态</Label>
                    <Select
                      value={draft.status}
                      onValueChange={(value) => patch({ status: value as JobApplicationStatus })}
                    >
                      <SelectTrigger className="h-8 w-full text-xs">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        {JOB_STATUS_ORDER.map((status) => (
                          <SelectItem key={status} value={status}>
                            {JOB_STATUS_LABELS[status]}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label htmlFor="app-date">投递日期</Label>
                    <Input
                      id="app-date"
                      type="date"
                      className="h-8 text-xs"
                      value={draft.applied_on}
                      onChange={(e) => patch({ applied_on: e.target.value })}
                    />
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label htmlFor="app-channel">投递渠道</Label>
                    <Input
                      id="app-channel"
                      className="h-8 text-xs"
                      value={draft.channel}
                      onChange={(e) => patch({ channel: e.target.value })}
                    />
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label htmlFor="app-city">工作城市</Label>
                    <Input
                      id="app-city"
                      className="h-8 text-xs"
                      value={draft.city}
                      onChange={(e) => patch({ city: e.target.value })}
                    />
                  </div>
                  <div className="flex flex-col gap-1 sm:col-span-2">
                    <Label htmlFor="app-resume-note">所投简历备注</Label>
                    <Input
                      id="app-resume-note"
                      className="h-8 text-xs"
                      value={draft.resume_note}
                      onChange={(e) => patch({ resume_note: e.target.value })}
                      placeholder="例如：后端简历 v3，附项目 Demo 链接"
                    />
                  </div>
                  <div className="flex flex-col gap-1 sm:col-span-2">
                    <Label htmlFor="app-url">岗位链接</Label>
                    <Input
                      id="app-url"
                      className="h-8 text-xs"
                      value={draft.job_url}
                      onChange={(e) => patch({ job_url: e.target.value })}
                      placeholder="https://..."
                    />
                  </div>
                </section>

                <ApplicationProjectsPanel
                  applicationId={detail.id}
                  targetRole={draft.role_title}
                  jdMd={draft.jd_md}
                  projects={detail.projects}
                  onBeforeAction={() => autoSave.flushNow()}
                />

                <ApplicationRoundsPanel
                  applicationId={detail.id}
                  rounds={detail.rounds}
                  onBeforeAction={() => autoSave.flushNow()}
                />

                <section className="flex flex-col gap-2 border-t pt-3">
                  <button
                    type="button"
                    onClick={() => setShowJd((prev) => !prev)}
                    className="flex items-center gap-1.5 text-xs font-semibold text-foreground hover:text-primary"
                  >
                    {showJd ? (
                      <ChevronDown className="size-3.5" />
                    ) : (
                      <ChevronRight className="size-3.5" />
                    )}
                    岗位 JD 原文
                  </button>
                  {showJd && (
                    <MarkdownEditor
                      docKey={`job-application:${detail.id}:jd`}
                      value={draft.jd_md}
                      onChange={(jd_md) => patch({ jd_md })}
                      placeholder="粘贴岗位 JD 原文，改写关联项目话术时会自动带入…"
                      compact
                    />
                  )}
                </section>

                <section className="flex flex-col gap-2 border-t pt-3 pb-4">
                  <button
                    type="button"
                    onClick={() => setShowNotes((prev) => !prev)}
                    className="flex items-center gap-1.5 text-xs font-semibold text-foreground hover:text-primary"
                  >
                    {showNotes ? (
                      <ChevronDown className="size-3.5" />
                    ) : (
                      <ChevronRight className="size-3.5" />
                    )}
                    投递备注
                  </button>
                  {showNotes && (
                    <MarkdownEditor
                      docKey={`job-application:${detail.id}:notes`}
                      value={draft.notes_md}
                      onChange={(notes_md) => patch({ notes_md })}
                      placeholder="记录内推人、薪资期望、笔试截图或沟通要点…"
                      compact
                    />
                  )}
                </section>
              </div>
            </>
          ) : (
            <div className="flex flex-1 items-center justify-center p-6 text-xs text-muted-foreground">
              {detailQuery.isError
                ? `加载失败：${toIpcError(detailQuery.error).message}`
                : "正在加载投递详情…"}
            </div>
          )}
        </SheetContent>
      </Sheet>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="删除投递记录"
        description={
          detail
            ? `确认删除「${detail.company} · ${detail.role_title}」？关联的面试轮次会一并移除，但知识库中的面经笔记与原项目会完整保留。`
            : ""
        }
        confirmLabel="确认删除"
        destructive
        pending={deleteApp.isPending}
        onConfirm={handleDelete}
      />
    </>
  );
}
