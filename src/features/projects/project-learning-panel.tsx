import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderOpen, Library, Plus, Trash2 } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { commands } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { useArticles } from "@/features/reading/api";
import { callIpc } from "@/lib/ipc";

interface ProjectLearningPanelProps {
  projectId: string;
}

export function ProjectLearningPanel({ projectId }: ProjectLearningPanelProps) {
  const navigate = useNavigate();
  const qc = useQueryClient();

  const allArticles = useArticles({ sort: "newest" });
  const allTopics = useQuery({
    queryKey: ["reading", "topics", false],
    queryFn: () => callIpc(() => commands.listReadingTopics(false)),
  });

  const linkedArticles = useQuery({
    queryKey: ["reading", "links", "project-articles", projectId],
    queryFn: () =>
      callIpc(() => commands.listReadingLinksBySource("project", projectId, "article")),
    enabled: projectId !== "",
  });
  const linkedTopics = useQuery({
    queryKey: ["reading", "links", "project-topics", projectId],
    queryFn: () =>
      callIpc(() => commands.listReadingLinksBySource("project", projectId, "topic")),
    enabled: projectId !== "",
  });

  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ["reading", "links"] });
  };

  const linkArticle = useMutation({
    mutationFn: (articleId: string) =>
      callIpc(() =>
        commands.linkReadingEntity("project", projectId, "article", articleId, "references_article"),
      ),
    onSuccess: refresh,
  });
  const unlinkArticle = useMutation({
    mutationFn: (articleId: string) =>
      callIpc(() =>
        commands.unlinkReadingEntity(
          "project",
          projectId,
          "article",
          articleId,
          "references_article",
        ),
      ),
    onSuccess: refresh,
  });
  const linkTopic = useMutation({
    mutationFn: (topicId: string) =>
      callIpc(() =>
        commands.linkReadingEntity("project", projectId, "topic", topicId, "references_topic"),
      ),
    onSuccess: refresh,
  });
  const unlinkTopic = useMutation({
    mutationFn: (topicId: string) =>
      callIpc(() =>
        commands.unlinkReadingEntity("project", projectId, "topic", topicId, "references_topic"),
      ),
    onSuccess: refresh,
  });

  const artIds = new Set((linkedArticles.data ?? []).map((a) => a.target_id));
  const topicIds = new Set((linkedTopics.data ?? []).map((t) => t.target_id));

  return (
    <section className="grid gap-3 rounded-lg border bg-card p-4 text-xs md:grid-cols-2">
      <div className="space-y-2">
        <div className="flex items-center gap-1.5 font-semibold text-muted-foreground">
          <Library className="size-3.5" />
          关联阅读文章
        </div>
        <div className="flex flex-wrap gap-1.5">
          {(linkedArticles.data ?? []).map((item) => (
            <Badge key={item.target_id} variant="secondary" className="gap-1 font-normal">
              <button
                type="button"
                onClick={() => navigate(`/reading/${item.target_id}`)}
                className="max-w-48 truncate hover:underline"
              >
                {item.title}
              </button>
              <button
                type="button"
                aria-label="解除文章关联"
                onClick={() => void unlinkArticle.mutateAsync(item.target_id)}
              >
                <Trash2 className="size-3 text-muted-foreground hover:text-destructive" />
              </button>
            </Badge>
          ))}
          {(linkedArticles.data ?? []).length === 0 && (
            <span className="text-muted-foreground">暂未关联文章</span>
          )}
        </div>
        <div className="flex flex-wrap gap-1 pt-1">
          {(allArticles.data ?? [])
            .filter((a) => !artIds.has(a.id))
            .slice(0, 6)
            .map((a) => (
              <button
                key={a.id}
                type="button"
                onClick={() => void linkArticle.mutateAsync(a.id)}
                className="flex max-w-48 items-center gap-0.5 rounded border px-1.5 py-0.5 text-[11px] text-muted-foreground hover:bg-muted hover:text-foreground"
              >
                <Plus className="size-2.5 shrink-0" />
                <span className="truncate">{a.title}</span>
              </button>
            ))}
        </div>
      </div>

      <div className="space-y-2">
        <div className="flex items-center gap-1.5 font-semibold text-muted-foreground">
          <FolderOpen className="size-3.5" />
          关联学习专题
        </div>
        <div className="flex flex-wrap gap-1.5">
          {(linkedTopics.data ?? []).map((item) => (
            <Badge key={item.target_id} variant="outline" className="gap-1 font-normal">
              <button
                type="button"
                onClick={() => navigate(`/topics/${item.target_id}`)}
                className="max-w-48 truncate hover:underline"
              >
                {item.title}
              </button>
              <button
                type="button"
                aria-label="解除专题关联"
                onClick={() => void unlinkTopic.mutateAsync(item.target_id)}
              >
                <Trash2 className="size-3 text-muted-foreground hover:text-destructive" />
              </button>
            </Badge>
          ))}
          {(linkedTopics.data ?? []).length === 0 && (
            <span className="text-muted-foreground">暂未关联专题</span>
          )}
        </div>
        <div className="flex flex-wrap gap-1 pt-1">
          {(allTopics.data ?? [])
            .filter((t) => !topicIds.has(t.id))
            .slice(0, 6)
            .map((t) => (
              <button
                key={t.id}
                type="button"
                onClick={() => void linkTopic.mutateAsync(t.id)}
                className="flex max-w-48 items-center gap-0.5 rounded border px-1.5 py-0.5 text-[11px] text-muted-foreground hover:bg-muted hover:text-foreground"
              >
                <Plus className="size-2.5 shrink-0" />
                <span className="truncate">{t.title}</span>
              </button>
            ))}
        </div>
      </div>
    </section>
  );
}
