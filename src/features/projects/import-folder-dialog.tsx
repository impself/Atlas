import { useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useNavigate } from "react-router-dom";
import { Check, FileText, FolderSearch, Loader2, Sparkles } from "lucide-react";
import type {
  DetectedSkill,
  ProjectFolderScan,
  ProjectKind,
  ProjectStatus,
} from "@/bindings";
import { Badge } from "@/components/ui/badge";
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
import { toIpcError } from "@/lib/ipc";
import { formatBytes, SELECT_CLASS, SKILL_CATEGORY_LABELS } from "@/lib/labels";
import { cn } from "@/lib/utils";
import { scanProjectFolder, useImportProjectFromFolder } from "./api";
import { PROJECT_KIND_LABELS, PROJECT_STATUS_LABELS } from "./project-labels";

interface ImportFolderDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

/**
 * 从本地项目文件夹只读解析并新建项目：
 * 自动提取名称、简介、Git 信息、技术栈、README 概览与架构文档，
 * 个人职责/口述介绍/简历描述留空由用户补充（预留后续 AI 自动分析上下文清单）。
 */
export function ImportFolderDialog({ open, onOpenChange }: ImportFolderDialogProps) {
  const navigate = useNavigate();
  const importMutation = useImportProjectFromFolder();

  const [scanning, setScanning] = useState(false);
  const [scan, setScan] = useState<ProjectFolderScan | null>(null);
  const [name, setName] = useState("");
  const [summary, setSummary] = useState("");
  const [status, setStatus] = useState<ProjectStatus>("active");
  const [kind, setKind] = useState<ProjectKind>("personal");
  const [repoUrl, setRepoUrl] = useState("");
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");
  const [includeOverview, setIncludeOverview] = useState(true);
  const [includeArch, setIncludeArch] = useState(true);
  const [selectedSkills, setSelectedSkills] = useState<Set<string>>(() => new Set());
  const [error, setError] = useState<string | null>(null);

  const reset = () => {
    setScan(null);
    setError(null);
    setScanning(false);
  };

  const handlePickFolder = async () => {
    try {
      setError(null);
      const picked = await openDialog({ directory: true, multiple: false });
      if (typeof picked !== "string") {
        return;
      }
      setScanning(true);
      const result = await scanProjectFolder(picked);
      setScan(result);
      setName(result.name);
      setSummary(result.summary);
      setStatus(result.suggested_status);
      setKind(result.suggested_kind);
      setRepoUrl(result.repo_url ?? "");
      setStartDate(result.start_date ?? "");
      setEndDate(result.end_date ?? "");
      setIncludeOverview(result.overview_md.trim() !== "");
      setIncludeArch(result.architecture_md.trim() !== "");
      setSelectedSkills(new Set(result.detected_skills.map((s) => s.name)));
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    } finally {
      setScanning(false);
    }
  };

  const toggleSkill = (skillName: string) => {
    setSelectedSkills((prev) => {
      const next = new Set(prev);
      if (next.has(skillName)) {
        next.delete(skillName);
      } else {
        next.add(skillName);
      }
      return next;
    });
  };

  const handleConfirmImport = async () => {
    if (!scan || name.trim() === "") {
      return;
    }
    try {
      setError(null);
      const chosenSkills: DetectedSkill[] = scan.detected_skills.filter((s) =>
        selectedSkills.has(s.name),
      );
      const created = await importMutation.mutateAsync({
        local_repo_path: scan.local_repo_path,
        name: name.trim(),
        summary: summary.trim(),
        overview_md: includeOverview ? scan.overview_md : "",
        architecture_md: includeArch ? scan.architecture_md : "",
        status,
        kind,
        repo_url: repoUrl.trim() || null,
        start_date: startDate.trim() || null,
        end_date: endDate.trim() || null,
        skills: chosenSkills,
      });
      reset();
      onOpenChange(false);
      navigate(`/projects/${created.id}`);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          reset();
        }
        onOpenChange(next);
      }}
    >
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>从本地文件夹导入项目</DialogTitle>
          <DialogDescription>
            只读扫描目录中的 README、架构文档、Git 配置与构建清单（自动跳过 .env 与密钥），其他主观材料由你补充。
          </DialogDescription>
        </DialogHeader>

        {!scan ? (
          <div className="flex flex-col items-center gap-3 rounded-lg border border-dashed bg-muted/25 p-8 text-center">
            <FolderSearch className="size-8 text-muted-foreground" />
            <div className="space-y-1">
              <p className="text-sm font-medium">选择一个本地代码仓库目录</p>
              <p className="text-xs text-muted-foreground">
                支持自动识别 Go / Rust / React / TypeScript / Python / Java / Docker / GitHub Actions 等技术栈与项目文档清单。
              </p>
            </div>
            <Button size="sm" disabled={scanning} onClick={() => void handlePickFolder()}>
              {scanning ? <Loader2 className="size-4 animate-spin" /> : <FolderSearch className="size-4" />}
              {scanning ? "正在扫描目录…" : "选择文件夹并解析"}
            </Button>
          </div>
        ) : (
          <div className="flex max-h-[60vh] flex-col gap-3.5 overflow-y-auto pr-1 text-xs">
            <div className="flex items-center justify-between gap-2 rounded-md border bg-muted/30 px-3 py-2">
              <span className="truncate font-mono text-[11px] text-muted-foreground">
                {scan.local_repo_path}
              </span>
              <Button variant="ghost" size="xs" onClick={() => void handlePickFolder()}>
                重新选择
              </Button>
            </div>

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              <div className="flex flex-col gap-1 sm:col-span-2">
                <Label htmlFor="import-name">项目名称 *</Label>
                <Input
                  id="import-name"
                  className="h-8 text-xs"
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                />
              </div>
              <div className="flex flex-col gap-1 sm:col-span-2">
                <Label htmlFor="import-summary">一句话简介</Label>
                <Input
                  id="import-summary"
                  className="h-8 text-xs"
                  value={summary}
                  onChange={(e) => setSummary(e.target.value)}
                  placeholder="可留空或手动精简"
                />
              </div>
              <div className="flex flex-col gap-1">
                <Label>状态</Label>
                <select
                  className={SELECT_CLASS}
                  value={status}
                  onChange={(e) => setStatus(e.target.value as ProjectStatus)}
                >
                  {(Object.keys(PROJECT_STATUS_LABELS) as ProjectStatus[]).map((s) => (
                    <option key={s} value={s}>
                      {PROJECT_STATUS_LABELS[s]}
                    </option>
                  ))}
                </select>
              </div>
              <div className="flex flex-col gap-1">
                <Label>定位</Label>
                <select
                  className={SELECT_CLASS}
                  value={kind}
                  onChange={(e) => setKind(e.target.value as ProjectKind)}
                >
                  {(Object.keys(PROJECT_KIND_LABELS) as ProjectKind[]).map((k) => (
                    <option key={k} value={k}>
                      {PROJECT_KIND_LABELS[k]}
                    </option>
                  ))}
                </select>
              </div>
              <div className="flex flex-col gap-1 sm:col-span-2">
                <Label htmlFor="import-repo">Git 仓库地址</Label>
                <Input
                  id="import-repo"
                  className="h-8 text-xs"
                  value={repoUrl}
                  onChange={(e) => setRepoUrl(e.target.value)}
                  placeholder="https://github.com/..."
                />
              </div>
              <div className="flex flex-col gap-1">
                <Label htmlFor="import-start">开始日期（Git 首次提交）</Label>
                <Input
                  id="import-start"
                  type="date"
                  className="h-8 text-xs"
                  value={startDate}
                  onChange={(e) => setStartDate(e.target.value)}
                />
              </div>
              <div className="flex flex-col gap-1">
                <Label htmlFor="import-end">最近日期（Git 最新提交）</Label>
                <Input
                  id="import-end"
                  type="date"
                  className="h-8 text-xs"
                  value={endDate}
                  onChange={(e) => setEndDate(e.target.value)}
                />
              </div>
            </div>

            <section className="flex flex-col gap-1.5">
              <div className="flex items-center justify-between">
                <Label>识别到的技术栈（已选 {selectedSkills.size} / {scan.detected_skills.length}）</Label>
                {scan.detected_skills.length > 0 && (
                  <button
                    type="button"
                    className="text-[11px] text-muted-foreground underline"
                    onClick={() =>
                      setSelectedSkills(
                        selectedSkills.size === scan.detected_skills.length
                          ? new Set()
                          : new Set(scan.detected_skills.map((s) => s.name)),
                      )
                    }
                  >
                    {selectedSkills.size === scan.detected_skills.length ? "全不选" : "全选"}
                  </button>
                )}
              </div>
              {scan.detected_skills.length === 0 ? (
                <p className="text-muted-foreground">未检测到常见构建清单，创建后可手动绑定技术栈。</p>
              ) : (
                <div className="flex flex-wrap gap-1.5">
                  {scan.detected_skills.map((skill) => {
                    const active = selectedSkills.has(skill.name);
                    return (
                      <button
                        key={skill.name}
                        type="button"
                        onClick={() => toggleSkill(skill.name)}
                        title={`识别自 ${skill.source_hint}（${SKILL_CATEGORY_LABELS[skill.category]}）`}
                        className={cn(
                          "inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11px] transition-colors",
                          active
                            ? "border-primary bg-primary text-primary-foreground"
                            : "bg-background text-muted-foreground hover:text-foreground",
                        )}
                      >
                        {active && <Check className="size-3" />}
                        <span>{skill.name}</span>
                        <span className="opacity-70">· {skill.source_hint}</span>
                      </button>
                    );
                  })}
                </div>
              )}
            </section>

            <section className="flex flex-col gap-1.5 rounded-lg border bg-card p-3">
              <Label>正文预填选项</Label>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={includeOverview}
                  disabled={scan.overview_md.trim() === ""}
                  onChange={(e) => setIncludeOverview(e.target.checked)}
                />
                <span>写入项目概览（README 摘要与关键文档索引表）</span>
              </label>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={includeArch}
                  disabled={scan.architecture_md.trim() === ""}
                  onChange={(e) => setIncludeArch(e.target.checked)}
                />
                <span>
                  写入架构与技术方案
                  {scan.architecture_source ? `（来自 ${scan.architecture_source}）` : "（未检测到架构文档）"}
                </span>
              </label>
            </section>

            {scan.detected_docs.length > 0 && (
              <section className="flex flex-col gap-1.5">
                <Label className="inline-flex items-center gap-1">
                  <FileText className="size-3.5" />
                  已索引关键文档（{scan.detected_docs.length} 份，预留给后续 AI 自动分析）
                </Label>
                <div className="flex max-h-24 flex-wrap gap-1 overflow-y-auto rounded-md border bg-muted/20 p-2">
                  {scan.detected_docs.slice(0, 18).map((doc) => (
                    <Badge key={doc.rel_path} variant="secondary" className="font-mono text-[10px] font-normal">
                      {doc.rel_path} ({formatBytes(doc.size_bytes)})
                    </Badge>
                  ))}
                  {scan.detected_docs.length > 18 && (
                    <span className="px-1 text-[10px] text-muted-foreground">
                      +{scan.detected_docs.length - 18} 份
                    </span>
                  )}
                </div>
              </section>
            )}

            <section className="flex flex-col gap-1 rounded-lg border border-dashed bg-muted/20 p-3">
              <p className="inline-flex items-center gap-1 font-medium text-foreground">
                <Sparkles className="size-3.5 text-muted-foreground" />
                以下内容留空，由你后续补充（未来接入 AI 可基于文档辅助生成草稿）：
              </p>
              <ul className="list-disc space-y-0.5 pl-4 text-muted-foreground">
                {scan.missing_fields.map((field) => (
                  <li key={field}>{field}</li>
                ))}
              </ul>
            </section>
          </div>
        )}

        {error !== null && (
          <p role="alert" className="text-xs text-destructive">
            {error}
          </p>
        )}

        <DialogFooter>
          <Button variant="outline" size="sm" onClick={() => onOpenChange(false)}>
            取消
          </Button>
          {scan && (
            <Button
              size="sm"
              disabled={name.trim() === "" || importMutation.isPending}
              onClick={() => void handleConfirmImport()}
            >
              {importMutation.isPending && <Loader2 className="size-3.5 animate-spin" />}
              创建项目并打开
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
