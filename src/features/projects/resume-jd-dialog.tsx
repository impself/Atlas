import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, ChevronRight, Copy, Loader2, Sparkles, Star } from "lucide-react";
import type {
  GenerateResumeVariantsResult,
  ProjectResumeVariant,
  ResumeStyle,
  ResumeVariantDraft,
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
import { Textarea } from "@/components/ui/textarea";
import { toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { useAiGenerateResumeVariants, useSaveResumeVariant } from "./resume-variants-api";

interface ResumeJdDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  projectId: string;
  projectName: string;
  hasLocalRepo: boolean;
  initialTargetRole?: string;
  initialJdText?: string;
  onBeforeRun?: () => Promise<void>;
  onSaved: (variant: ProjectResumeVariant) => void;
}

const ANGLE_LABELS: Record<string, string> = {
  jd_aligned: "JD 精准投递",
  architecture_depth: "系统纵深向",
  one_page_elite: "一页纸极简",
};

/** 按目标岗位 JD 生成 3 个高水准 STAR 简历版本的预览与保存弹窗。 */
export function ResumeJdDialog({
  open,
  onOpenChange,
  projectId,
  projectName,
  hasLocalRepo,
  initialTargetRole,
  initialJdText,
  onBeforeRun,
  onSaved,
}: ResumeJdDialogProps) {
  const generate = useAiGenerateResumeVariants();
  const saveVariant = useSaveResumeVariant(projectId);

  const [targetRole, setTargetRole] = useState(initialTargetRole ?? "");
  const [jdText, setJdText] = useState(initialJdText ?? "");
  const [style, setStyle] = useState<ResumeStyle>("standard");
  const [includeLocalDocs, setIncludeLocalDocs] = useState(hasLocalRepo);
  const [result, setResult] = useState<GenerateResumeVariantsResult | null>(null);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [customLabels, setCustomLabels] = useState<Record<number, string>>({});
  const [savedIndices, setSavedIndices] = useState<Record<number, string>>({});
  const [showStarBreakdown, setShowStarBreakdown] = useState(false);
  const [showDiagnostics, setShowDiagnostics] = useState(false);
  const [copiedIdx, setCopiedIdx] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const wasOpenRef = useRef(false);
  useEffect(() => {
    if (open && !wasOpenRef.current) {
      if (initialTargetRole !== undefined) {
        setTargetRole(initialTargetRole);
      }
      if (initialJdText !== undefined) {
        setJdText(initialJdText);
      }
      setIncludeLocalDocs(hasLocalRepo);
      setResult(null);
      setSelectedIdx(0);
      setCustomLabels({});
      setSavedIndices({});
      setShowStarBreakdown(false);
      setShowDiagnostics(false);
      setError(null);
    }
    wasOpenRef.current = open;
  }, [open, initialTargetRole, initialJdText, hasLocalRepo]);

  const variants = result?.variants ?? [];
  const activeDraft: ResumeVariantDraft | null = variants[selectedIdx] ?? null;

  const handleGenerate = async () => {
    const trimmed = jdText.trim();
    if (!trimmed) {
      setError("请先粘贴目标岗位 JD 描述");
      return;
    }
    try {
      setError(null);
      setResult(null);
      setSelectedIdx(0);
      setCustomLabels({});
      setSavedIndices({});
      if (onBeforeRun) {
        await onBeforeRun();
      }
      const data = await generate.mutateAsync({
        project_id: projectId,
        target_role: targetRole.trim(),
        jd_text: trimmed,
        style,
        include_local_docs: includeLocalDocs && hasLocalRepo,
      });
      setResult(data);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleCopy = async (idx: number, content: string) => {
    if (!content.trim()) {
      return;
    }
    try {
      await navigator.clipboard.writeText(content.trim());
      setCopiedIdx(idx);
      window.setTimeout(() => setCopiedIdx((cur) => (cur === idx ? null : cur)), 1500);
    } catch {
      setError("复制失败，请手动选中复制");
    }
  };

  const handleSave = async (idx: number, draft: ResumeVariantDraft, setActive: boolean) => {
    if (!result) {
      return;
    }
    const label = (customLabels[idx] ?? draft.label).trim() || draft.label;
    try {
      setError(null);
      const saved = await saveVariant.mutateAsync({
        project_id: projectId,
        label,
        target_role: result.target_role ?? targetRole.trim(),
        jd_text: jdText.trim(),
        focus_angle: draft.focus_angle ?? "general",
        content_md: draft.content_md ?? "",
        match_summary: {
          target_role: result.target_role ?? targetRole.trim(),
          style: result.style ?? style,
          rationale: draft.rationale ?? "",
          jd_keywords_matched: result.jd_keywords_matched ?? [],
          jd_gaps: result.jd_gaps ?? [],
          missing_metrics: result.missing_metrics ?? [],
          context_chars: result.context_chars ?? 0,
          used_docs: result.used_docs ?? [],
          source_counts: result.source_counts,
        },
        set_active: setActive,
      });
      setSavedIndices((prev) => ({
        ...prev,
        [idx]: setActive ? "已存为默认版本" : "已另存为版本",
      }));
      onSaved(saved);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const matched = result?.jd_keywords_matched ?? [];
  const gaps = result?.jd_gaps ?? [];
  const metrics = result?.missing_metrics ?? [];

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="flex max-h-[88vh] max-w-3xl flex-col gap-3">
        <DialogHeader>
          <DialogTitle>按岗位 JD 生成 STAR 简历 — {projectName}</DialogTitle>
          <DialogDescription>
            自动聚合项目档案、架构、技术栈、决策、踩坑与亮点，按大厂优质简历标准生成 3 个差异化版本。
          </DialogDescription>
        </DialogHeader>

        <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto pr-1 text-xs">
          <div className="grid grid-cols-1 gap-2.5 rounded-lg border bg-muted/20 p-3 sm:grid-cols-2">
            <div className="flex flex-col gap-1">
              <Label htmlFor="resume-jd-role" className="text-xs">
                目标岗位名称（可选，不填则从 JD 自动提炼）
              </Label>
              <Input
                id="resume-jd-role"
                className="h-8 text-xs"
                value={targetRole}
                onChange={(e) => setTargetRole(e.target.value)}
                placeholder="如：大模型 Agent 基础设施工程师"
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label className="text-xs">简历版式风格</Label>
              <div className="flex gap-1.5">
                <Button
                  type="button"
                  size="sm"
                  variant={style === "standard" ? "default" : "outline"}
                  className="h-8 flex-1 text-xs"
                  onClick={() => setStyle("standard")}
                >
                  标准大厂版（4 条）
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant={style === "compact" ? "default" : "outline"}
                  className="h-8 flex-1 text-xs"
                  onClick={() => setStyle("compact")}
                >
                  一页纸极简版（3 条）
                </Button>
              </div>
            </div>

            <div className="flex flex-col gap-1 sm:col-span-2">
              <div className="flex items-center justify-between">
                <Label htmlFor="resume-jd-text" className="text-xs">
                  粘贴目标岗位 JD（岗位职责与任职要求）
                </Label>
                <span className="text-[11px] text-muted-foreground">{jdText.trim().length} 字</span>
              </div>
              <Textarea
                id="resume-jd-text"
                rows={4}
                value={jdText}
                onChange={(e) => setJdText(e.target.value)}
                placeholder="直接粘贴招聘 JD 全文，模型会自动提取关键词、对齐表达并给出匹配诊断…"
                className="text-xs leading-relaxed"
              />
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 sm:col-span-2">
              <label className="flex items-center gap-2 text-muted-foreground">
                <input
                  type="checkbox"
                  checked={includeLocalDocs && hasLocalRepo}
                  disabled={!hasLocalRepo}
                  onChange={(e) => setIncludeLocalDocs(e.target.checked)}
                />
                <span>
                  {hasLocalRepo
                    ? "一并读取本地仓库 README / PRD / arch / DESIGN / PROGRESS（跳过密钥）"
                    : "未配置本地仓库目录，将基于项目内已沉淀资料生成"}
                </span>
              </label>
              <Button
                type="button"
                size="sm"
                disabled={generate.isPending || jdText.trim() === ""}
                onClick={() => void handleGenerate()}
              >
                {generate.isPending ? (
                  <Loader2 className="mr-1.5 size-3.5 animate-spin" />
                ) : (
                  <Sparkles className="mr-1.5 size-3.5" />
                )}
                {generate.isPending
                  ? "深度生成中（约 30–90 秒）…"
                  : result
                    ? "重新生成 3 个版本"
                    : "生成 3 个 STAR 版本"}
              </Button>
            </div>
          </div>

          {error !== null && (
            <p role="alert" className="rounded border border-destructive/40 bg-destructive/10 px-3 py-2 text-destructive">
              {error}
            </p>
          )}

          {result && activeDraft && (
            <div className="flex flex-col gap-3">
              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted-foreground">
                <span>
                  岗位：<strong className="text-foreground">{result.target_role || "通用"}</strong> ·
                  发送 {result.context_chars ?? 0} 字 · 技术栈 {result.source_counts?.skill_count ?? 0} ·
                  决策 {result.source_counts?.decision_count ?? 0} ·
                  踩坑 {result.source_counts?.pitfall_count ?? 0} ·
                  亮点 {result.source_counts?.harvest_count ?? 0}
                  {(result.used_docs?.length ?? 0) > 0
                    ? ` · 本地文档 ${(result.used_docs ?? []).join("、")}`
                    : ""}
                </span>
                {(gaps.length > 0 || metrics.length > 0) && (
                  <button
                    type="button"
                    className="inline-flex items-center gap-1 text-foreground underline underline-offset-2"
                    onClick={() => setShowDiagnostics((v) => !v)}
                  >
                    {showDiagnostics ? <ChevronDown className="size-3" /> : <ChevronRight className="size-3" />}
                    JD 缺口与补测建议（{gaps.length + metrics.length}）
                  </button>
                )}
              </div>

              {matched.length > 0 && (
                <div className="flex flex-wrap items-center gap-1">
                  <span className="text-[11px] text-muted-foreground">已匹配 JD：</span>
                  {matched.map((kw, i) => (
                    <Badge key={i} variant="secondary" className="text-[10px] font-normal">
                      {kw}
                    </Badge>
                  ))}
                </div>
              )}

              {showDiagnostics && (
                <div className="grid gap-2 rounded-md border border-dashed bg-muted/20 p-2.5 sm:grid-cols-2">
                  {gaps.length > 0 && (
                    <div>
                      <p className="font-medium text-foreground">当前材料未覆盖的 JD 要求：</p>
                      <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                        {gaps.map((g, i) => (
                          <li key={i}>{g}</li>
                        ))}
                      </ul>
                    </div>
                  )}
                  {metrics.length > 0 && (
                    <div>
                      <p className="font-medium text-foreground">最值得补测的高含金量指标：</p>
                      <ul className="mt-1 list-disc space-y-0.5 pl-4 text-muted-foreground">
                        {metrics.map((m, i) => (
                          <li key={i}>{m}</li>
                        ))}
                      </ul>
                    </div>
                  )}
                </div>
              )}

              <div className="flex flex-wrap gap-1.5 border-b pb-2">
                {variants.map((v, idx) => (
                  <button
                    key={idx}
                    type="button"
                    onClick={() => setSelectedIdx(idx)}
                    className={cn(
                      "flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-xs transition-colors",
                      selectedIdx === idx
                        ? "border-primary bg-primary/10 font-medium text-foreground"
                        : "bg-card text-muted-foreground hover:border-ring hover:text-foreground",
                    )}
                  >
                    <span>{customLabels[idx] ?? v.label}</span>
                    {v.focus_angle && (
                      <Badge variant="outline" className="text-[10px] font-normal">
                        {ANGLE_LABELS[v.focus_angle] ?? v.focus_angle}
                      </Badge>
                    )}
                    {savedIndices[idx] && (
                      <Check className="size-3 text-emerald-600" />
                    )}
                  </button>
                ))}
              </div>

              <div className="flex flex-col gap-2.5 rounded-lg border bg-card p-3.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <Label htmlFor="resume-draft-label" className="shrink-0 text-xs">
                      保存名称
                    </Label>
                    <Input
                      id="resume-draft-label"
                      className="h-7 max-w-xs text-xs"
                      value={customLabels[selectedIdx] ?? activeDraft.label}
                      onChange={(e) =>
                        setCustomLabels((prev) => ({ ...prev, [selectedIdx]: e.target.value }))
                      }
                    />
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Button
                      type="button"
                      size="xs"
                      variant="ghost"
                      onClick={() => void handleCopy(selectedIdx, activeDraft.content_md ?? "")}
                    >
                      {copiedIdx === selectedIdx ? (
                        <Check className="size-3 text-emerald-600" />
                      ) : (
                        <Copy className="size-3" />
                      )}
                      {copiedIdx === selectedIdx ? "已复制" : "复制"}
                    </Button>
                    <Button
                      type="button"
                      size="xs"
                      variant="outline"
                      disabled={saveVariant.isPending}
                      onClick={() => void handleSave(selectedIdx, activeDraft, false)}
                    >
                      另存为备选版本
                    </Button>
                    <Button
                      type="button"
                      size="xs"
                      disabled={saveVariant.isPending}
                      onClick={() => void handleSave(selectedIdx, activeDraft, true)}
                    >
                      <Star className="size-3" />
                      存为默认主版本
                    </Button>
                  </div>
                </div>

                {savedIndices[selectedIdx] && (
                  <p className="text-[11px] text-emerald-600">
                    {savedIndices[selectedIdx]}（可继续切换另存其他候选版本，或关闭弹窗编辑微调）
                  </p>
                )}

                {activeDraft.rationale && (
                  <p className="rounded bg-muted/40 px-2.5 py-1.5 text-[11px] text-muted-foreground">
                    包装策略：{activeDraft.rationale}
                  </p>
                )}

                <pre className="whitespace-pre-wrap rounded-md border bg-background p-3 font-sans text-xs leading-relaxed text-foreground">
                  {activeDraft.content_md || "（空）"}
                </pre>

                {(activeDraft.bullets?.length ?? 0) > 0 && (
                  <div>
                    <button
                      type="button"
                      className="inline-flex items-center gap-1 text-[11px] text-muted-foreground hover:text-foreground"
                      onClick={() => setShowStarBreakdown((v) => !v)}
                    >
                      {showStarBreakdown ? (
                        <ChevronDown className="size-3" />
                      ) : (
                        <ChevronRight className="size-3" />
                      )}
                      查看逐条 STAR 拆解（便于面试口述准备）
                    </button>
                    {showStarBreakdown && (
                      <div className="mt-2 space-y-1.5">
                        {(activeDraft.bullets ?? []).map((b, bi) => (
                          <div key={bi} className="rounded border bg-muted/20 p-2 text-[11px]">
                            <div className="font-medium text-foreground">{b.title}</div>
                            <div className="mt-0.5 text-muted-foreground">
                              <strong>S/T：</strong>
                              {b.situation_task}
                            </div>
                            <div className="text-muted-foreground">
                              <strong>A：</strong>
                              {b.action}
                            </div>
                            <div className="text-muted-foreground">
                              <strong>R：</strong>
                              {b.result}
                            </div>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </div>
            </div>
          )}
        </div>

        <DialogFooter>
          <Button type="button" variant="outline" size="sm" onClick={() => onOpenChange(false)}>
            关闭
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
