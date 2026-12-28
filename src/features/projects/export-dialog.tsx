import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { Check, Copy, Download, FolderOutput } from "lucide-react";
import type { ExportMode, RenderedMarkdown } from "@/bindings";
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
import { flushProjectEdits } from "@/stores/dirty";
import { exportProjectMarkdown, previewProjectMarkdown } from "./api";

interface ExportDialogProps {
  projectId: string;
  projectName: string;
  onOpenChange: (open: boolean) => void;
}

export function ExportDialog({ projectId, projectName, onOpenChange }: ExportDialogProps) {
  const [mode, setMode] = useState<ExportMode>("archive");
  const [preview, setPreview] = useState<{
    projectId: string;
    mode: ExportMode;
    content: RenderedMarkdown;
  } | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const ready = preview?.projectId === projectId && preview.mode === mode ? preview.content : null;
  const assetCount = ready?.asset_refs.length ?? 0;

  useEffect(() => {
    let active = true;
    setPreview(null);
    setPreviewError(null);
    setCopied(false);
    setError(null);
    setStatusMessage(null);
    void flushProjectEdits(projectId)
      .then(() => active ? previewProjectMarkdown(projectId, mode) : null)
      .then((content) => {
        if (active && content) {
          setPreview({ projectId, mode, content });
        }
      })
      .catch((err: unknown) => {
        if (active) {
          setPreviewError(toIpcError(err).message);
        }
      });
    return () => {
      active = false;
    };
  }, [projectId, mode]);

  const copyToClipboard = async () => {
    if (!ready) return;
    try {
      setError(null);
      await navigator.clipboard.writeText(ready.markdown);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      setError("复制剪贴板失败，请手动全选复制。");
    }
  };

  const handleSaveFile = async () => {
    if (!ready) return;
    try {
      setError(null);
      const suffix =
        mode === "archive"
          ? "archive"
          : mode === "resume_star"
            ? "resume-star"
            : "interview";
      const dest = await saveDialog({
        defaultPath: `${projectName}-${suffix}.md`,
        filters: [{ name: "Markdown", extensions: ["md"] }],
      });
      if (!dest) {
        return;
      }
      const res = await exportProjectMarkdown(projectId, mode, dest, false);
      setStatusMessage(`已导出至：${res.output_path}`);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleSaveFolderWithAssets = async () => {
    if (!ready) return;
    try {
      setError(null);
      const dir = await openDialog({ directory: true, multiple: false });
      if (typeof dir !== "string") {
        return;
      }
      const res = await exportProjectMarkdown(projectId, mode, dir, true);
      setStatusMessage(`已导出（含 ${res.copied_assets} 张引用图片）至：${res.output_path}`);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <Dialog open onOpenChange={onOpenChange}>
      <DialogContent className="max-w-3xl">
        <DialogHeader>
          <DialogTitle>导出 Markdown — {projectName}</DialogTitle>
          <DialogDescription>
            完整档案含全部记录与 YAML Frontmatter；简历素材侧重经历与 STAR；面试材料按 PRD A6 仅输出本项目重点内容。
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="inline-flex rounded-lg bg-muted p-1">
            {(
              [
                { id: "archive" as const, label: "完整档案" },
                { id: "resume_star" as const, label: "简历 STAR 素材" },
                { id: "interview" as const, label: "面试材料" },
              ] as const
            ).map((item) => {
              const active = mode === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setMode(item.id)}
                  className={`relative rounded-md px-3 py-1 text-xs font-medium transition-colors ${
                    active ? "text-foreground" : "text-muted-foreground hover:text-foreground/80"
                  }`}
                >
                  {active && (
                    <motion.span
                      layoutId="export-mode-pill"
                      transition={{ type: "spring", stiffness: 500, damping: 38 }}
                      className="absolute inset-0 rounded-md bg-background shadow-xs"
                    />
                  )}
                  <span className="relative z-10">{item.label}</span>
                </button>
              );
            })}
          </div>
          <span className="text-xs text-muted-foreground">
            {assetCount > 0 ? `引用 ${assetCount} 张本地图片` : "未引用本地图片"}
          </span>
        </div>

        <pre className="max-h-96 overflow-auto rounded-lg border bg-muted/40 p-4 font-mono text-xs whitespace-pre-wrap">
          {ready?.markdown ?? (previewError ? "无法生成预览" : "正在保存修改并生成预览…")}
        </pre>

        {(previewError ?? error) && <p className="text-xs text-destructive">{previewError ?? error}</p>}
        {statusMessage !== null && <p className="text-xs text-emerald-600 dark:text-emerald-400">{statusMessage}</p>}

        <DialogFooter className="sm:justify-between">
          <Button variant="outline" size="sm" onClick={() => void copyToClipboard()} disabled={!ready}>
            {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
            {copied ? "已复制" : "复制 Markdown"}
          </Button>
          <div className="flex flex-wrap gap-2">
            {assetCount > 0 && (
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void handleSaveFolderWithAssets()}
                disabled={!ready}
              >
                <FolderOutput className="size-3.5" />
                导出目录（含图片）
              </Button>
            )}
            <Button size="sm" onClick={() => void handleSaveFile()} disabled={!ready}>
              <Download className="size-3.5" />
              导出 .md 文件
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
