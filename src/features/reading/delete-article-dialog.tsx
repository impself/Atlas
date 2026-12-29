import { useState } from "react";
import { AlertTriangle } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { toIpcError } from "@/lib/ipc";
import { useArticleDeleteImpact, useDeleteArticle } from "./api";

interface DeleteArticleDialogProps {
  articleId: string | null;
  articleTitle?: string;
  onOpenChange: (open: boolean) => void;
  onDeleted?: () => void;
}

export function DeleteArticleDialog({
  articleId,
  articleTitle,
  onOpenChange,
  onDeleted,
}: DeleteArticleDialogProps) {
  const open = articleId !== null;
  const impact = useArticleDeleteImpact(articleId ?? "", open);
  const remove = useDeleteArticle();
  const [error, setError] = useState<string | null>(null);

  const handleConfirm = async () => {
    if (!articleId || remove.isPending) {
      return;
    }
    setError(null);
    try {
      await remove.mutateAsync(articleId);
      onOpenChange(false);
      onDeleted?.();
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const data = impact.data;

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
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2 text-base">
            <AlertTriangle className="size-4 text-destructive" />
            删除这篇版本
          </DialogTitle>
        </DialogHeader>

        <div className="space-y-3 text-sm">
          <p className="font-medium break-words">{data?.title ?? articleTitle ?? "选中的文章"}</p>
          {impact.isLoading ? (
            <p className="text-xs text-muted-foreground">正在统计关联内容…</p>
          ) : data ? (
            <div className="rounded-md border bg-muted/40 p-3 text-xs leading-6 text-muted-foreground">
              <div>同来源其他版本：{data.other_version_count} 篇，将会保留</div>
              <div>引用图片：{data.image_count} 张，仍被其他资料使用的图片不会删除</div>
              <div>关联分析报告：{data.analysis_count} 份，将一并删除</div>
              <div>关联对话与记忆：{data.chat_turn_count} 轮与 {data.memory_count} 条，将一并删除</div>
              <div>专题关联：{data.topic_link_count} 处，将自动解除</div>
              <div>已保留的阅读笔记：{data.preserved_note_count} 篇，笔记与来源摘录会保留</div>
            </div>
          ) : null}
          {error && <p className="text-xs text-destructive">{error}</p>}
        </div>

        <DialogFooter>
          <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
            取消
          </Button>
          <Button
            type="button"
            variant="destructive"
            disabled={remove.isPending || impact.isLoading}
            onClick={() => void handleConfirm()}
          >
            {remove.isPending ? "删除中…" : "确认删除"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
