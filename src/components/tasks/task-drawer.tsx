import { Activity, CheckCircle2, Loader2, Square, XCircle } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { commands, type TaskSnapshot } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useReadingTaskEvents, useReadingTaskStore } from "@/features/reading/ai-api";
import { callIpc } from "@/lib/ipc";

const KIND_LABELS = new Map<string, string>([
  ["import", "导入"],
  ["card", "阅读卡"],
  ["analysis", "深入分析"],
  ["classify", "智能分类"],
  ["chat", "文章问答"],
  ["research", "全馆研究"],
  ["compare", "多篇比较"],
  ["topic_qa", "专题问答"],
  ["novelty", "新增价值"],
  ["profile", "个人画像"],
]);

function stateLabel(task: TaskSnapshot): string {
  switch (task.state) {
    case "queued":
      return "排队中";
    case "running":
      return "进行中";
    case "saving":
      return "保存中";
    case "completed":
      return "已完成";
    case "failed":
      return "失败";
    case "cancelled":
      return "已取消";
  }
}

function StateIcon({ state }: { state: TaskSnapshot["state"] }) {
  if (state === "queued" || state === "running" || state === "saving") {
    return <Loader2 className="size-3.5 animate-spin text-primary" />;
  }
  if (state === "completed") {
    return <CheckCircle2 className="size-3.5 text-emerald-600" />;
  }
  if (state === "failed") {
    return <XCircle className="size-3.5 text-destructive" />;
  }
  return <Square className="size-3 text-muted-foreground" />;
}

export function TaskDrawer() {
  useReadingTaskEvents();
  const navigate = useNavigate();
  const tasks = useReadingTaskStore((s) => s.tasks);
  const streams = useReadingTaskStore((s) => s.streams);
  const open = useReadingTaskStore((s) => s.open);
  const setOpen = useReadingTaskStore((s) => s.setOpen);

  const activeCount = tasks.filter(
    (t) => t.state === "queued" || t.state === "running" || t.state === "saving",
  ).length;

  const handleCancel = async (taskId: string) => {
    try {
      await callIpc(() => commands.cancelReadingTask(taskId));
    } catch {
      // 取消失败时等待任务状态事件刷新
    }
  };

  if (tasks.length === 0 && !open) {
    return null;
  }

  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        className="fixed right-5 bottom-5 z-40 flex items-center gap-2 rounded-full border bg-background px-3.5 py-2 text-xs font-medium shadow-md transition-colors hover:bg-muted"
      >
        <Activity className="size-3.5" />
        <span>任务</span>
        {activeCount > 0 ? (
          <Badge variant="default" className="h-5 min-w-5 justify-center px-1.5 tabular-nums">
            {activeCount}
          </Badge>
        ) : (
          <span className="tabular-nums text-muted-foreground">{tasks.length}</span>
        )}
      </button>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-xl">
          <DialogHeader>
            <DialogTitle className="text-base">后台任务</DialogTitle>
          </DialogHeader>
          <div className="max-h-[65vh] space-y-2.5 overflow-y-auto pr-1">
            {tasks.length === 0 ? (
              <p className="py-8 text-center text-xs text-muted-foreground">暂无任务记录</p>
            ) : (
              tasks.map((task) => {
                const isRunning =
                  task.state === "queued" || task.state === "running" || task.state === "saving";
                const streamText = streams[task.id] ?? "";
                return (
                  <div key={task.id} className="rounded-lg border bg-card p-3 text-xs">
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <StateIcon state={task.state} />
                          <Badge variant="secondary" className="text-[11px] font-normal">
                            {KIND_LABELS.get(task.kind) ?? task.kind}
                          </Badge>
                          <span className="truncate font-medium">{task.title || "未命名任务"}</span>
                        </div>
                        <div className="mt-1 flex items-center gap-2 text-muted-foreground">
                          <span>{stateLabel(task)}</span>
                          <span>{task.message}</span>
                        </div>
                      </div>
                      <div className="flex shrink-0 items-center gap-1">
                        {isRunning && (
                          <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            className="h-7 px-2 text-xs"
                            onClick={() => void handleCancel(task.id)}
                          >
                            取消
                          </Button>
                        )}
                        {task.article_id && (
                          <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            className="h-7 px-2 text-xs"
                            onClick={() => {
                              setOpen(false);
                              navigate(`/reading/${task.article_id}`);
                            }}
                          >
                            查看
                          </Button>
                        )}
                      </div>
                    </div>
                    {task.error && (
                      <p className="mt-2 rounded bg-destructive/10 px-2 py-1 text-destructive">
                        {task.error}
                      </p>
                    )}
                    {isRunning && streamText && (
                      <pre className="mt-2 max-h-28 overflow-y-auto rounded bg-muted/60 p-2 font-mono text-[11px] whitespace-pre-wrap text-muted-foreground">
                        {streamText}
                      </pre>
                    )}
                  </div>
                );
              })
            )}
          </div>
        </DialogContent>
      </Dialog>
    </>
  );
}
