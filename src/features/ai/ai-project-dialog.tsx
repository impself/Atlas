import { useState } from "react";
import { Loader2, Sparkles } from "lucide-react";
import type { AiProjectAnalysis } from "@/bindings";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { toIpcError } from "@/lib/ipc";
import { useAiAnalyzeProject } from "./api";

export interface ProjectAiPatch {
  responsibilities_md?: string;
  intro_short_md?: string;
  intro_long_md?: string;
  resume_md?: string;
}

interface AiProjectDialogProps {
  projectId: string;
  projectName: string;
  hasLocalRepo: boolean;
  onBeforeRun?: () => Promise<void>;
  onApply: (patch: ProjectAiPatch) => void;
}

/** ① 项目深度分析按钮与预览弹窗：勾选采纳后才写入草稿，绝不静默覆盖。 */
export function AiProjectButton({
  projectId,
  projectName,
  hasLocalRepo,
  onBeforeRun,
  onApply,
}: AiProjectDialogProps) {
  const analyze = useAiAnalyzeProject();
  const [open, setOpen] = useState(false);
  const [includeLocalDocs, setIncludeLocalDocs] = useState(hasLocalRepo);
  const [result, setResult] = useState<AiProjectAnalysis | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [checks, setChecks] = useState({
    responsibilities: true,
    introShort: true,
    introLong: true,
    resume: true,
  });

  const handleRun = async () => {
    try {
      setError(null);
      setResult(null);
      if (onBeforeRun) {
        await onBeforeRun();
      }
      const data = await analyze.mutateAsync({ projectId, includeLocalDocs });
      setResult(data);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleApply = () => {
    if (!result) {
      return;
    }
    const patch: ProjectAiPatch = {};
    if (checks.responsibilities && result.responsibilities_md.trim() !== "") {
      patch.responsibilities_md = result.responsibilities_md;
    }
    if (checks.introShort && result.intro_short_md.trim() !== "") {
      patch.intro_short_md = result.intro_short_md;
    }
    if (checks.introLong && result.intro_long_md.trim() !== "") {
      patch.intro_long_md = result.intro_long_md;
    }
    if (checks.resume && result.resume_md.trim() !== "") {
      patch.resume_md = result.resume_md;
    }
    onApply(patch);
    setOpen(false);
  };

  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="sm"
        onClick={() => {
          setIncludeLocalDocs(hasLocalRepo);
          setError(null);
          setOpen(true);
        }}
      >
        <Sparkles className="size-3.5" />
        AI 分析
      </Button>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>AI 深度分析 — {projectName}</DialogTitle>
            <DialogDescription>
              仅基于客观材料生成个人职责、30 秒/3 分钟介绍与简历草稿；严禁编造数字，缺失处标 `[待补充]`。
            </DialogDescription>
          </DialogHeader>

          <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border bg-muted/25 px-3 py-2 text-xs">
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={includeLocalDocs}
                disabled={!hasLocalRepo}
                onChange={(e) => setIncludeLocalDocs(e.target.checked)}
              />
              <span>
                {hasLocalRepo
                  ? "一并读取本地仓库 README / prd / arch / DESIGN / PROGRESS 文档（跳过 .env 与密钥）"
                  : "当前项目未绑定本地仓库目录，仅基于已填写内容分析"}
              </span>
            </label>
            <Button size="xs" disabled={analyze.isPending} onClick={() => void handleRun()}>
              {analyze.isPending ? <Loader2 className="size-3 animate-spin" /> : <Sparkles className="size-3" />}
              {result ? "重新生成" : "开始分析"}
            </Button>
          </div>

          {error !== null && (
            <p role="alert" className="text-xs text-destructive">
              {error}
            </p>
          )}

          {result && (
            <div className="flex max-h-[55vh] flex-col gap-3 overflow-y-auto pr-1 text-xs">
              <p className="text-[11px] text-muted-foreground">
                本次发送约 {result.context_chars ?? 0} 字符
                {(result.used_docs?.length ?? 0) > 0
                  ? ` · 读取文档：${(result.used_docs ?? []).join("、")}`
                  : ""}
              </p>

              <DraftField
                checked={checks.introShort}
                onToggle={() => setChecks((c) => ({ ...c, introShort: !c.introShort }))}
                label="30 秒介绍"
                content={result.intro_short_md}
              />
              <DraftField
                checked={checks.introLong}
                onToggle={() => setChecks((c) => ({ ...c, introLong: !c.introLong }))}
                label="3 分钟介绍"
                content={result.intro_long_md}
              />
              <DraftField
                checked={checks.responsibilities}
                onToggle={() =>
                  setChecks((c) => ({ ...c, responsibilities: !c.responsibilities }))
                }
                label="个人职责框架"
                content={result.responsibilities_md}
              />
              <DraftField
                checked={checks.resume}
                onToggle={() => setChecks((c) => ({ ...c, resume: !c.resume }))}
                label="简历项目描述草稿"
                content={result.resume_md}
              />

              {(result.notes?.length ?? 0) > 0 && (
                <div className="rounded-md border border-dashed bg-muted/20 p-2.5">
                  <p className="font-medium">建议你重点核实 / 补充：</p>
                  <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                    {(result.notes ?? []).map((n, idx) => (
                      <li key={idx}>{n}</li>
                    ))}
                  </ul>
                </div>
              )}
            </div>
          )}

          <DialogFooter>
            <Button variant="outline" size="sm" onClick={() => setOpen(false)}>
              取消
            </Button>
            {result && (
              <Button size="sm" onClick={handleApply}>
                应用勾选项到项目草稿
              </Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

function DraftField({
  checked,
  onToggle,
  label,
  content,
}: {
  checked: boolean;
  onToggle: () => void;
  label: string;
  content: string;
}) {
  return (
    <label className="flex flex-col gap-1 rounded-lg border bg-card p-3">
      <span className="flex items-center gap-2 font-semibold">
        <input type="checkbox" checked={checked} onChange={onToggle} />
        {label}
      </span>
      <pre className="whitespace-pre-wrap font-sans text-xs leading-relaxed text-muted-foreground">
        {content || "（空）"}
      </pre>
    </label>
  );
}
