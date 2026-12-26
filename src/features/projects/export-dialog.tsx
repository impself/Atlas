import { useEffect, useState } from "react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { Check, Copy, Download, FolderOutput } from "lucide-react";
import type { ExportMode } from "@/bindings";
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
import { exportProjectMarkdown, previewProjectMarkdown } from "./api";

interface ExportDialogProps {
  projectId: string;
  projectName: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

/** 项目 Markdown 导出弹窗：完整档案 / 简历 STAR 模式切换、实时预览、复制与落盘。 */
export function ExportDialog({ projectId, projectName, open, onOpenChange }: ExportDialogProps) {
  const [mode, setMode] = useState<ExportMode>("archive");
  const [markdown, setMarkdown] = useState("");
  const [assetCount, setAssetCount] = useState(0);
  const [loading, setLoading] = useState(false);
  const [copied, setCopied] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      return;
    }
    let active = true;
    setLoading(true);
    setError(null);
    setStatusMessage(null);
    void previewProjectMarkdown(projectId, mode)
      .then((res) => {
        if (active) {
          setMarkdown(res.markdown);
          setAssetCount(res.asset_refs.length);
        }
      })
      .catch((err: unknown) => {
        if (active) {
          setError(toIpcError(err).message);
        }
      })
      .finally(() => {
        if (active) {
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, [open, projectId, mode]);

  const copyToClipboard = async () => {
    try {
      await navigator.clipboard.writeText(markdown);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      setError("复制剪贴板失败，请手动全选复制。");
    }
  };

  const handleSaveFile = async () => {
    try {
      setError(null);
      const suffix = mode === "archive" ? "archive" : "resume-star";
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
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-3xl">
        <DialogHeader>
          <DialogTitle>导出 Markdown — {projectName}</DialogTitle>
          <DialogDescription>
            支持完整档案复盘（含 YAML Frontmatter 与相对路径图片）或精炼简历 STAR 素材。
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="inline-flex rounded-lg bg-muted p-1">
            <button
              type="button"
              onClick={() => setMode("archive")}
              className={`rounded-md px-3 py-1 text-xs font-medium transition-colors ${
                mode === "archive" ? "bg-background shadow-xs" : "text-muted-foreground"
              }`}
            >
              完整档案
            </button>
            <button
              type="button"
              onClick={() => setMode("resume_star")}
              className={`rounded-md px-3 py-1 text-xs font-medium transition-colors ${
                mode === "resume_star" ? "bg-background shadow-xs" : "text-muted-foreground"
              }`}
            >
              简历 STAR 素材
            </button>
          </div>
          <span className="text-xs text-muted-foreground">
            {assetCount > 0 ? `引用 ${assetCount} 张本地图片` : "未引用本地图片"}
          </span>
        </div>

        <pre className="max-h-96 overflow-auto rounded-lg border bg-muted/40 p-4 font-mono text-xs whitespace-pre-wrap">
          {loading ? "正在生成预览…" : markdown}
        </pre>

        {error !== null && <p className="text-xs text-destructive">{error}</p>}
        {statusMessage !== null && <p className="text-xs text-emerald-600 dark:text-emerald-400">{statusMessage}</p>}

        <DialogFooter className="sm:justify-between">
          <Button variant="outline" size="sm" onClick={() => void copyToClipboard()} disabled={loading}>
            {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
            {copied ? "已复制" : "复制 Markdown"}
          </Button>
          <div className="flex flex-wrap gap-2">
            {assetCount > 0 && (
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void handleSaveFolderWithAssets()}
                disabled={loading}
              >
                <FolderOutput className="size-3.5" />
                导出目录（含图片）
              </Button>
            )}
            <Button size="sm" onClick={() => void handleSaveFile()} disabled={loading}>
              <Download className="size-3.5" />
              导出 .md 文件
            </Button>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
