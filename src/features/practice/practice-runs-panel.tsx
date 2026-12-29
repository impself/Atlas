import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CheckCircle2, Plus, Trash2 } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { commands, type PracticeRun, type PracticeStatus } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { useProjects } from "@/features/projects/api";
import { formatReadingDate } from "@/features/reading/reading-helpers";
import { callIpc, toIpcError } from "@/lib/ipc";
import { SELECT_CLASS } from "@/lib/labels";
import { queryKeys } from "@/lib/query-keys";

const STATUS_LABELS: Record<PracticeStatus, string> = {
  draft: "草稿",
  running: "进行中",
  verified: "通过",
  failed: "未通过",
};

interface PracticeRunsDialogProps {
  noteId: string | null;
  noteTitle: string;
  onOpenChange: (open: boolean) => void;
}

export function PracticeRunsDialog({
  noteId,
  noteTitle,
  onOpenChange,
}: PracticeRunsDialogProps) {
  const navigate = useNavigate();
  const qc = useQueryClient();
  const open = noteId !== null;
  const runs = useQuery({
    queryKey: queryKeys.reading.practiceRuns(noteId ?? ""),
    queryFn: () => callIpc(() => commands.listPracticeRuns(noteId ?? "")),
    enabled: open && noteId !== "",
  });

  const [editing, setEditing] = useState<PracticeRun | null>(null);
  const [linkProjectId, setLinkProjectId] = useState("");
  const allProjects = useProjects();
  const activeRunId = editing?.id ?? "";
  const linkedPitfalls = useQuery({
    queryKey: ["reading", "links", "practice-pitfalls", activeRunId],
    queryFn: () =>
      callIpc(() => commands.listReadingLinksBySource("practice_run", activeRunId, "pitfall")),
    enabled: open && activeRunId !== "",
  });
  const linkedDecisions = useQuery({
    queryKey: ["reading", "links", "practice-decisions", activeRunId],
    queryFn: () =>
      callIpc(() => commands.listReadingLinksBySource("practice_run", activeRunId, "decision")),
    enabled: open && activeRunId !== "",
  });
  const projectPitfalls = useQuery({
    queryKey: ["pitfalls", "for-practice-link", linkProjectId],
    queryFn: () => callIpc(() => commands.listPitfalls({ project_id: linkProjectId })),
    enabled: open && activeRunId !== "" && linkProjectId !== "",
  });
  const projectDecisions = useQuery({
    queryKey: ["decisions", "for-practice-link", linkProjectId],
    queryFn: () => callIpc(() => commands.listDecisions(linkProjectId)),
    enabled: open && activeRunId !== "" && linkProjectId !== "",
  });
  const linkEvidence = useMutation({
    mutationFn: ({ targetType, targetId }: { targetType: "pitfall" | "decision"; targetId: string }) =>
      callIpc(() =>
        commands.linkReadingEntity(
          "practice_run",
          activeRunId,
          targetType,
          targetId,
          "evidences_practice",
        ),
      ),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["reading", "links"] });
    },
    onError: (err) => setError(toIpcError(err).message),
  });
  const unlinkEvidence = useMutation({
    mutationFn: ({ targetType, targetId }: { targetType: "pitfall" | "decision"; targetId: string }) =>
      callIpc(() =>
        commands.unlinkReadingEntity(
          "practice_run",
          activeRunId,
          targetType,
          targetId,
          "evidences_practice",
        ),
      ),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["reading", "links"] });
    },
    onError: (err) => setError(toIpcError(err).message),
  });
  const [title, setTitle] = useState("");
  const [environment, setEnvironment] = useState("");
  const [steps, setSteps] = useState("");
  const [expected, setExpected] = useState("");
  const [actual, setActual] = useState("");
  const [evidence, setEvidence] = useState("");
  const [conclusion, setConclusion] = useState("");
  const [status, setStatus] = useState<PracticeStatus>("draft");
  const [confirmed, setConfirmed] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const resetForm = () => {
    setEditing(null);
    setTitle("");
    setEnvironment("");
    setSteps("");
    setExpected("");
    setActual("");
    setEvidence("");
    setConclusion("");
    setStatus("draft");
    setConfirmed(false);
    setError(null);
  };

  const loadRun = (run: PracticeRun) => {
    setEditing(run);
    setTitle(run.title);
    setEnvironment(run.environment);
    setSteps(run.steps);
    setExpected(run.expected);
    setActual(run.actual);
    setEvidence(run.evidence);
    setConclusion(run.conclusion);
    setStatus(run.status);
    setConfirmed(run.confirmed);
    setError(null);
  };

  const save = useMutation({
    mutationFn: () =>
      callIpc(() =>
        commands.savePracticeRun({
          id: editing?.id ?? null,
          expected_revision: editing?.revision ?? null,
          note_id: noteId ?? "",
          title,
          environment,
          steps,
          expected,
          actual,
          evidence,
          conclusion,
          status,
          confirmed,
        }),
      ),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.reading.practiceRuns(noteId ?? "") });
      void qc.invalidateQueries({ queryKey: ["reading", "notes"] });
      void qc.invalidateQueries({ queryKey: queryKeys.reading.profileStats() });
      resetForm();
    },
  });

  const remove = useMutation({
    mutationFn: (id: string) => callIpc(() => commands.deletePracticeRun(id)),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: queryKeys.reading.practiceRuns(noteId ?? "") });
      void qc.invalidateQueries({ queryKey: ["reading", "notes"] });
      void qc.invalidateQueries({ queryKey: queryKeys.reading.profileStats() });
    },
  });

  const handleSave = async () => {
    setError(null);
    try {
      await save.mutateAsync();
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-3xl">
        <DialogHeader>
          <DialogTitle className="text-base">实践验证 · {noteTitle}</DialogTitle>
        </DialogHeader>
        <div className="grid max-h-[75vh] gap-4 overflow-y-auto md:grid-cols-[240px_1fr]">
          <div className="space-y-2 border-r pr-3">
            <Button type="button" size="sm" variant="outline" className="w-full" onClick={resetForm}>
              <Plus className="mr-1.5 size-3.5" />
              新建实验记录
            </Button>
            {(runs.data ?? []).map((run) => (
              <div
                key={run.id}
                className="flex items-start justify-between gap-1 rounded-md border bg-card p-2 text-xs"
              >
                <button
                  type="button"
                  onClick={() => loadRun(run)}
                  className="min-w-0 flex-1 text-left"
                >
                  <div className="truncate font-medium">{run.title}</div>
                  <div className="mt-1 flex items-center gap-1.5 text-[11px] text-muted-foreground">
                    <Badge variant={run.status === "verified" ? "default" : "secondary"} className="text-[10px]">
                      {STATUS_LABELS[run.status]}
                    </Badge>
                    <span>{formatReadingDate(run.updated_at)}</span>
                  </div>
                </button>
                <button
                  type="button"
                  aria-label="删除实验"
                  onClick={() => void remove.mutateAsync(run.id)}
                >
                  <Trash2 className="size-3.5 text-muted-foreground hover:text-destructive" />
                </button>
              </div>
            ))}
          </div>

          <div className="space-y-3 text-xs">
            <div className="grid gap-2 sm:grid-cols-2">
              <div className="space-y-1">
                <Label className="text-xs">实验标题</Label>
                <Input value={title} onChange={(e) => setTitle(e.target.value)} />
              </div>
              <div className="space-y-1">
                <Label className="text-xs">状态</Label>
                <Select
                  value={status}
                  onValueChange={(v) => {
                    const next = v as PracticeStatus;
                    setStatus(next);
                    if (next !== "verified") {
                      setConfirmed(false);
                    }
                  }}
                >
                  <SelectTrigger className="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="draft">草稿</SelectItem>
                    <SelectItem value="running">进行中</SelectItem>
                    <SelectItem value="verified">通过</SelectItem>
                    <SelectItem value="failed">未通过</SelectItem>
                  </SelectContent>
                </Select>
              </div>
            </div>
            <div className="space-y-1">
              <Label className="text-xs">环境</Label>
              <Input
                value={environment}
                onChange={(e) => {
                  setEnvironment(e.target.value);
                  setConfirmed(false);
                }}
              />
            </div>
            <div className="space-y-1">
              <Label className="text-xs">步骤</Label>
              <Textarea
                rows={2}
                value={steps}
                onChange={(e) => {
                  setSteps(e.target.value);
                  setConfirmed(false);
                }}
              />
            </div>
            <div className="grid gap-2 sm:grid-cols-2">
              <div className="space-y-1">
                <Label className="text-xs">预期结果</Label>
                <Textarea
                  rows={2}
                  value={expected}
                  onChange={(e) => {
                    setExpected(e.target.value);
                    setConfirmed(false);
                  }}
                />
              </div>
              <div className="space-y-1">
                <Label className="text-xs">实际结果</Label>
                <Textarea
                  rows={2}
                  value={actual}
                  onChange={(e) => {
                    setActual(e.target.value);
                    setConfirmed(false);
                  }}
                />
              </div>
            </div>
            <div className="space-y-1">
              <Label className="text-xs">证据</Label>
              <Textarea
                rows={2}
                value={evidence}
                onChange={(e) => {
                  setEvidence(e.target.value);
                  setConfirmed(false);
                }}
              />
            </div>
            <div className="space-y-1">
              <Label className="text-xs">结论</Label>
              <Textarea
                rows={2}
                value={conclusion}
                onChange={(e) => {
                  setConclusion(e.target.value);
                  setConfirmed(false);
                }}
              />
            </div>
            {status === "verified" && (
              <label className="flex cursor-pointer items-center gap-2 rounded border bg-muted/40 p-2">
                <input
                  type="checkbox"
                  checked={confirmed}
                  onChange={(e) => setConfirmed(e.target.checked)}
                  className="accent-primary"
                />
                <CheckCircle2 className="size-3.5 text-emerald-600" />
                <span>我已人工核对环境、步骤、结果与证据均真实有效</span>
              </label>
            )}
            {editing && (
              <div className="space-y-2 rounded-md border bg-muted/20 p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-medium text-muted-foreground">关联项目踩坑 / 架构决策</span>
                  <select
                    aria-label="选择要关联的项目"
                    className={SELECT_CLASS}
                    value={linkProjectId}
                    onChange={(e) => setLinkProjectId(e.target.value)}
                  >
                    <option value="">选择项目加载踩坑与决策…</option>
                    {(allProjects.data ?? []).map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </select>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {(linkedPitfalls.data ?? []).map((item) => (
                    <Badge key={`pitfall-${item.target_id}`} variant="secondary" className="gap-1 font-normal">
                      <button
                        type="button"
                        onClick={() => {
                          onOpenChange(false);
                          navigate(`/pitfalls?drawer=${item.target_id}`);
                        }}
                        className="max-w-44 truncate hover:underline"
                      >
                        踩坑：{item.title}
                      </button>
                      <button
                        type="button"
                        aria-label="解除踩坑关联"
                        onClick={() =>
                          void unlinkEvidence.mutateAsync({
                            targetType: "pitfall",
                            targetId: item.target_id,
                          })
                        }
                      >
                        <Trash2 className="size-3 text-muted-foreground hover:text-destructive" />
                      </button>
                    </Badge>
                  ))}
                  {(linkedDecisions.data ?? []).map((item) => (
                    <Badge key={`decision-${item.target_id}`} variant="outline" className="gap-1 font-normal">
                      {/* 链接项只带目标编号，跳转前先取决策拿到所属项目；路由与命令面板/踩坑回链一致 */}
                      <button
                        type="button"
                        className="max-w-44 truncate hover:underline"
                        onClick={async () => {
                          try {
                            const decision = await callIpc(() => commands.getDecision(item.target_id));
                            onOpenChange(false);
                            navigate(`/projects/${decision.project_id}?tab=decisions&drawer=${decision.id}`);
                          } catch (err) {
                            setError(toIpcError(err).message);
                          }
                        }}
                      >
                        决策：{item.title}
                      </button>
                      <button
                        type="button"
                        aria-label="解除决策关联"
                        onClick={() =>
                          void unlinkEvidence.mutateAsync({
                            targetType: "decision",
                            targetId: item.target_id,
                          })
                        }
                      >
                        <Trash2 className="size-3 text-muted-foreground hover:text-destructive" />
                      </button>
                    </Badge>
                  ))}
                </div>
                {linkProjectId !== "" && (
                  <div className="grid gap-2 border-t pt-2 sm:grid-cols-2">
                    <div className="space-y-1">
                      <span className="text-[11px] text-muted-foreground">添加踩坑</span>
                      <div className="flex max-h-24 flex-wrap gap-1 overflow-y-auto">
                        {(projectPitfalls.data ?? [])
                          .filter(
                            (p) =>
                              !(linkedPitfalls.data ?? []).some((lp) => lp.target_id === p.id),
                          )
                          .map((p) => (
                            <button
                              key={p.id}
                              type="button"
                              onClick={() =>
                                void linkEvidence.mutateAsync({
                                  targetType: "pitfall",
                                  targetId: p.id,
                                })
                              }
                              className="flex max-w-44 items-center gap-0.5 rounded border bg-card px-1.5 py-0.5 text-[11px] text-muted-foreground hover:bg-muted hover:text-foreground"
                            >
                              <Plus className="size-2.5 shrink-0" />
                              <span className="truncate">{p.title}</span>
                            </button>
                          ))}
                      </div>
                    </div>
                    <div className="space-y-1">
                      <span className="text-[11px] text-muted-foreground">添加决策</span>
                      <div className="flex max-h-24 flex-wrap gap-1 overflow-y-auto">
                        {(projectDecisions.data ?? [])
                          .filter(
                            (d) =>
                              !(linkedDecisions.data ?? []).some((ld) => ld.target_id === d.id),
                          )
                          .map((d) => (
                            <button
                              key={d.id}
                              type="button"
                              onClick={() =>
                                void linkEvidence.mutateAsync({
                                  targetType: "decision",
                                  targetId: d.id,
                                })
                              }
                              className="flex max-w-44 items-center gap-0.5 rounded border bg-card px-1.5 py-0.5 text-[11px] text-muted-foreground hover:bg-muted hover:text-foreground"
                            >
                              <Plus className="size-2.5 shrink-0" />
                              <span className="truncate">{d.title}</span>
                            </button>
                          ))}
                      </div>
                    </div>
                  </div>
                )}
              </div>
            )}
            {error && <p className="text-destructive">{error}</p>}
            <div className="flex justify-end gap-2">
              <Button type="button" size="sm" disabled={save.isPending} onClick={() => void handleSave()}>
                {editing ? "更新记录" : "保存记录"}
              </Button>
            </div>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
