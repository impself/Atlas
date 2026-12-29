import { useState } from "react";
import { Check, Sparkles, Trash2, X } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { toIpcError } from "@/lib/ipc";
import { useTagGraph, useTagGraphMutations } from "./ai-api";

interface TagGraphDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function TagGraphDialog({ open, onOpenChange }: TagGraphDialogProps) {
  const graph = useTagGraph();
  const mut = useTagGraphMutations();

  const [aliasInput, setAliasInput] = useState("");
  const [canonicalInput, setCanonicalInput] = useState("");
  const [childTag, setChildTag] = useState("");
  const [parentTag, setParentTag] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const run = async (fn: () => Promise<unknown>, okText?: string) => {
    setError(null);
    setNotice(null);
    try {
      await fn();
      if (okText) {
        setNotice(okText);
      }
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  const data = graph.data;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle className="flex items-center justify-between pr-6 text-base">
            <span>阅读标签整理</span>
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={mut.generateSuggestions.isPending}
              onClick={() =>
                void run(async () => {
                  const count = await mut.generateSuggestions.mutateAsync();
                  setNotice(count > 0 ? `已生成 ${count} 条合并建议` : "没有发现新的相似标签");
                })
              }
            >
              <Sparkles className="mr-1.5 size-3.5" />
              查找相似标签
            </Button>
          </DialogTitle>
        </DialogHeader>

        <div className="max-h-[70vh] space-y-5 overflow-y-auto pr-1 text-sm">
          {error && <p className="text-xs text-destructive">{error}</p>}
          {notice && <p className="text-xs text-muted-foreground">{notice}</p>}

          {data && data.suggestions.length > 0 && (
            <section className="space-y-2">
              <h3 className="text-xs font-medium text-muted-foreground">待确认合并建议</h3>
              <div className="space-y-1.5">
                {data.suggestions.map((sug) => (
                  <div
                    key={`${sug.alias}->${sug.canonical}`}
                    className="flex items-center justify-between gap-2 rounded-md border bg-muted/30 px-3 py-2 text-xs"
                  >
                    <div className="min-w-0 flex-1">
                      <span className="font-medium">{sug.alias}</span>
                      <span className="mx-1.5 text-muted-foreground">并入</span>
                      <span className="font-medium">{sug.canonical}</span>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      <Button
                        type="button"
                        size="icon-sm"
                        variant="ghost"
                        aria-label="确认合并"
                        onClick={() =>
                          void run(
                            () =>
                              mut.confirmMerge.mutateAsync({
                                alias: sug.alias,
                                canonical: sug.canonical,
                              }),
                            `已将 ${sug.alias} 合并到 ${sug.canonical}`,
                          )
                        }
                      >
                        <Check className="size-3.5 text-emerald-600" />
                      </Button>
                      <Button
                        type="button"
                        size="icon-sm"
                        variant="ghost"
                        aria-label="拒绝建议"
                        onClick={() =>
                          void run(() =>
                            mut.rejectMerge.mutateAsync({
                              alias: sug.alias,
                              canonical: sug.canonical,
                            }),
                          )
                        }
                      >
                        <X className="size-3.5 text-muted-foreground" />
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}

          <section className="space-y-2">
            <h3 className="text-xs font-medium text-muted-foreground">添加别名归并</h3>
            <div className="flex flex-wrap gap-2">
              <Input
                value={aliasInput}
                onChange={(e) => setAliasInput(e.target.value)}
                placeholder="别名标签"
                className="min-w-36 flex-1"
              />
              <Input
                value={canonicalInput}
                onChange={(e) => setCanonicalInput(e.target.value)}
                placeholder="主标签"
                className="min-w-36 flex-1"
              />
              <Button
                type="button"
                variant="outline"
                disabled={!aliasInput.trim() || !canonicalInput.trim()}
                onClick={() =>
                  void run(async () => {
                    await mut.upsertAlias.mutateAsync({
                      alias: aliasInput.trim(),
                      canonical: canonicalInput.trim(),
                    });
                    setAliasInput("");
                    setCanonicalInput("");
                  }, "已保存别名并归并")
                }
              >
                保存别名
              </Button>
            </div>
            {data && data.aliases.length > 0 && (
              <div className="flex flex-wrap gap-1.5">
                {data.aliases.map((item) => (
                  <Badge key={item.alias} variant="secondary" className="gap-1.5 font-normal">
                    <span>{item.alias}</span>
                    <span className="opacity-60">→</span>
                    <span>{item.canonical}</span>
                    <button
                      type="button"
                      aria-label="删除别名"
                      onClick={() => void run(() => mut.deleteAlias.mutateAsync(item.alias))}
                    >
                      <Trash2 className="size-3 text-muted-foreground hover:text-destructive" />
                    </button>
                  </Badge>
                ))}
              </div>
            )}
          </section>

          <section className="space-y-2">
            <h3 className="text-xs font-medium text-muted-foreground">设置上下级关系</h3>
            <div className="flex flex-wrap gap-2">
              <Input
                value={childTag}
                onChange={(e) => setChildTag(e.target.value)}
                placeholder="下级标签"
                className="min-w-36 flex-1"
              />
              <Input
                value={parentTag}
                onChange={(e) => setParentTag(e.target.value)}
                placeholder="上级标签"
                className="min-w-36 flex-1"
              />
              <Button
                type="button"
                variant="outline"
                disabled={!childTag.trim() || !parentTag.trim()}
                onClick={() =>
                  void run(async () => {
                    await mut.upsertRelation.mutateAsync({
                      tag: childTag.trim(),
                      parent: parentTag.trim(),
                    });
                    setChildTag("");
                    setParentTag("");
                  }, "已保存层级关系")
                }
              >
                保存层级
              </Button>
            </div>
            {data && data.relations.length > 0 && (
              <div className="flex flex-wrap gap-1.5">
                {data.relations.map((item) => (
                  <Badge key={item.tag} variant="outline" className="gap-1.5 font-normal">
                    <span>{item.parent}</span>
                    <span className="opacity-60">›</span>
                    <span>{item.tag}</span>
                    <button
                      type="button"
                      aria-label="删除层级"
                      onClick={() => void run(() => mut.deleteRelation.mutateAsync(item.tag))}
                    >
                      <Trash2 className="size-3 text-muted-foreground hover:text-destructive" />
                    </button>
                  </Badge>
                ))}
              </div>
            )}
          </section>

          <section className="space-y-2">
            <h3 className="text-xs font-medium text-muted-foreground">当前标签</h3>
            {!data || data.tags.length === 0 ? (
              <p className="text-xs text-muted-foreground">还没有标签</p>
            ) : (
              <div className="flex flex-wrap gap-1.5">
                {data.tags.map((item) => (
                  <Badge key={item.tag} variant="secondary" className="gap-1.5 font-normal">
                    <span>{item.tag}</span>
                    <span className="tabular-nums opacity-65">{item.count}</span>
                  </Badge>
                ))}
              </div>
            )}
          </section>
        </div>
      </DialogContent>
    </Dialog>
  );
}
