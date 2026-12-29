import { useState, type FormEvent } from "react";
import { Check } from "lucide-react";
import type { JobApplicationDetail, JobApplicationStatus } from "@/bindings";
import { Button } from "@/components/ui/button";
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
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { useProjects } from "@/features/projects/api";
import { toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { useCreateJobApplication } from "./api";
import { JOB_STATUS_LABELS, JOB_STATUS_ORDER } from "./career-labels";

interface CreateApplicationDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCreated: (created: JobApplicationDetail) => void;
}

function todayLocalDate(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

/** 一步新建求职投递弹窗，支持直接勾选关联的 Atlas 项目。 */
export function CreateApplicationDialog({
  open,
  onOpenChange,
  onCreated,
}: CreateApplicationDialogProps) {
  const projectsQuery = useProjects();
  const createApp = useCreateJobApplication();

  const [company, setCompany] = useState("");
  const [roleTitle, setRoleTitle] = useState("");
  const [status, setStatus] = useState<JobApplicationStatus>("applied");
  const [appliedOn, setAppliedOn] = useState(todayLocalDate);
  const [channel, setChannel] = useState("");
  const [city, setCity] = useState("");
  const [resumeNote, setResumeNote] = useState("");
  const [jobUrl, setJobUrl] = useState("");
  const [selectedProjectIds, setSelectedProjectIds] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);

  const projects = projectsQuery.data ?? [];

  const resetForm = () => {
    setCompany("");
    setRoleTitle("");
    setStatus("applied");
    setAppliedOn(todayLocalDate());
    setChannel("");
    setCity("");
    setResumeNote("");
    setJobUrl("");
    setSelectedProjectIds([]);
    setError(null);
  };

  const toggleProject = (id: string) => {
    setSelectedProjectIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  };

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    if (createApp.isPending) {
      return;
    }
    if (company.trim() === "" || roleTitle.trim() === "") {
      setError("请填写公司名称和岗位名称");
      return;
    }
    try {
      setError(null);
      const created = await createApp.mutateAsync({
        company: company.trim(),
        role_title: roleTitle.trim(),
        status,
        applied_on: appliedOn.trim() || null,
        channel: channel.trim(),
        city: city.trim(),
        resume_note: resumeNote.trim(),
        job_url: jobUrl.trim(),
        projects: selectedProjectIds.map((project_id) => ({
          project_id,
          variant_id: null,
        })),
      });
      resetForm();
      onOpenChange(false);
      onCreated(created);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          setError(null);
        }
        onOpenChange(next);
      }}
    >
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle>新建投递</DialogTitle>
          <DialogDescription>记录基本投递信息并勾选关联项目，详情与 JD 可在抽屉中补充。</DialogDescription>
        </DialogHeader>

        <form onSubmit={(e) => void handleSubmit(e)} className="flex flex-col gap-3 text-xs">
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex flex-col gap-1">
              <Label htmlFor="career-new-company">公司名称</Label>
              <Input
                id="career-new-company"
                autoFocus
                value={company}
                onChange={(e) => setCompany(e.target.value)}
                placeholder="例如：字节跳动"
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="career-new-role">岗位名称</Label>
              <Input
                id="career-new-role"
                value={roleTitle}
                onChange={(e) => setRoleTitle(e.target.value)}
                placeholder="例如：后端开发工程师"
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label>当前状态</Label>
              <Select
                value={status}
                onValueChange={(value) => setStatus(value as JobApplicationStatus)}
              >
                <SelectTrigger className="h-9 w-full text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {JOB_STATUS_ORDER.map((item) => (
                    <SelectItem key={item} value={item}>
                      {JOB_STATUS_LABELS[item]}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="career-new-date">投递日期</Label>
              <Input
                id="career-new-date"
                type="date"
                value={appliedOn}
                onChange={(e) => setAppliedOn(e.target.value)}
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="career-new-channel">投递渠道</Label>
              <Input
                id="career-new-channel"
                value={channel}
                onChange={(e) => setChannel(e.target.value)}
                placeholder="官网、内推、牛客、Boss"
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="career-new-city">工作城市</Label>
              <Input
                id="career-new-city"
                value={city}
                onChange={(e) => setCity(e.target.value)}
                placeholder="例如：上海"
              />
            </div>
            <div className="flex flex-col gap-1 sm:col-span-2">
              <Label htmlFor="career-new-resume-note">所投简历备注</Label>
              <Input
                id="career-new-resume-note"
                value={resumeNote}
                onChange={(e) => setResumeNote(e.target.value)}
                placeholder="例如：后端简历 v3，突出并发与存储"
              />
            </div>
            <div className="flex flex-col gap-1 sm:col-span-2">
              <Label htmlFor="career-new-url">岗位链接</Label>
              <Input
                id="career-new-url"
                value={jobUrl}
                onChange={(e) => setJobUrl(e.target.value)}
                placeholder="https://..."
              />
            </div>
          </div>

          <div className="flex flex-col gap-1.5">
            <Label>关联项目</Label>
            {projects.length === 0 ? (
              <p className="rounded-md border border-dashed px-3 py-2 text-muted-foreground">
                暂无可关联的项目，后续也可在投递详情中补充。
              </p>
            ) : (
              <div className="flex max-h-36 flex-wrap gap-1.5 overflow-y-auto rounded-md border bg-muted/15 p-2">
                {projects.map((project) => {
                  const active = selectedProjectIds.includes(project.id);
                  return (
                    <button
                      key={project.id}
                      type="button"
                      onClick={() => toggleProject(project.id)}
                      className={cn(
                        "inline-flex items-center gap-1 rounded-md border px-2.5 py-1 text-xs transition-colors",
                        active
                          ? "border-primary bg-primary/10 font-medium text-foreground"
                          : "bg-background text-muted-foreground hover:border-ring hover:text-foreground",
                      )}
                    >
                      {active && <Check className="size-3 text-primary" />}
                      <span className="max-w-44 truncate">{project.name}</span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {error !== null && (
            <p role="alert" className="text-xs text-destructive">
              {error}
            </p>
          )}

          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => onOpenChange(false)}
            >
              取消
            </Button>
            <Button type="submit" size="sm" disabled={createApp.isPending}>
              {createApp.isPending ? "创建中…" : "创建投递"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
