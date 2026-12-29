import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderKanban, FolderPlus, Layers, Plus, Trash2 } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { commands } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useProjects } from "@/features/projects/api";
import { useSkills } from "@/features/skills/api";
import { callIpc, toIpcError } from "@/lib/ipc";
import { SELECT_CLASS } from "@/lib/labels";
import { queryKeys } from "@/lib/query-keys";

interface ArticleLinksSectionProps {
  articleId: string;
}

export function ArticleLinksSection({ articleId }: ArticleLinksSectionProps) {
  const navigate = useNavigate();
  const qc = useQueryClient();
  const projects = useProjects();
  const skills = useSkills();
  const [selectedTopicId, setSelectedTopicId] = useState("");
  const [topicFeedback, setTopicFeedback] = useState<{ id: string; title: string } | null>(null);
  const [linkError, setLinkError] = useState<string | null>(null);

  const topics = useQuery({
    queryKey: ["reading", "topics", false],
    queryFn: () => callIpc(() => commands.listReadingTopics(false)),
  });

  const linkedProjects = useQuery({
    queryKey: ["reading", "links", "article-projects", articleId],
    queryFn: () =>
      callIpc(() => commands.listReadingLinksByTarget("article", articleId, "project")),
    enabled: articleId !== "",
  });
  const linkedSkills = useQuery({
    queryKey: ["reading", "links", "article-skills", articleId],
    queryFn: () =>
      callIpc(() => commands.listReadingLinksBySource("article", articleId, "skill")),
    enabled: articleId !== "",
  });

  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ["reading", "links"] });
  };

  const linkProject = useMutation({
    mutationFn: (projectId: string) =>
      callIpc(() =>
        commands.linkReadingEntity(
          "project",
          projectId,
          "article",
          articleId,
          "references_article",
        ),
      ),
    onSuccess: refresh,
  });
  const unlinkProject = useMutation({
    mutationFn: (projectId: string) =>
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
  const linkSkill = useMutation({
    mutationFn: (skillId: string) =>
      callIpc(() =>
        commands.linkReadingEntity(
          "article",
          articleId,
          "skill",
          skillId,
          "uses_skill",
        ),
      ),
    onSuccess: refresh,
  });
  const unlinkSkill = useMutation({
    mutationFn: (skillId: string) =>
      callIpc(() =>
        commands.unlinkReadingEntity(
          "article",
          articleId,
          "skill",
          skillId,
          "uses_skill",
        ),
      ),
    onSuccess: refresh,
  });
  const addToTopic = useMutation({
    mutationFn: (topicId: string) =>
      callIpc(() => commands.addArticleToTopic(topicId, articleId)),
    onSuccess: async (_, topicId) => {
      // 专题详情页此刻未挂载（非激活查询）：refetchType "all" 确保缓存先更新完，
      // 点击成功提示里的专题名返回时立即看到新成员数，而不是先闪现旧的 3 篇
      await qc.invalidateQueries({
        queryKey: queryKeys.reading.topicDetail(topicId),
        refetchType: "all",
      });
      const target = (topics.data ?? []).find((t) => t.id === topicId);
      setTopicFeedback(target ? { id: target.id, title: target.title } : null);
      setLinkError(null);
      setSelectedTopicId("");
      void qc.invalidateQueries({ queryKey: ["reading", "topics"] });
    },
    onError: (err) => setLinkError(toIpcError(err).message),
  });

  const projIds = new Set((linkedProjects.data ?? []).map((p) => p.source_id));
  const skillIds = new Set((linkedSkills.data ?? []).map((s) => s.target_id));

  return (
    <section className="space-y-3 rounded-md border bg-card p-3 text-xs">
      <div className="space-y-1.5">
        <span className="flex items-center gap-1.5 font-medium text-muted-foreground">
          <FolderKanban className="size-3.5" />
          关联项目
        </span>
        <div className="flex flex-wrap gap-1.5">
          {(linkedProjects.data ?? []).map((item) => (
            <Badge key={item.source_id} variant="secondary" className="gap-1 font-normal">
              <button
                type="button"
                onClick={() => navigate(`/projects/${item.source_id}`)}
                className="hover:underline"
              >
                {item.title}
              </button>
              <button
                type="button"
                aria-label="解除项目关联"
                onClick={() => void unlinkProject.mutateAsync(item.source_id)}
              >
                <Trash2 className="size-3 text-muted-foreground hover:text-destructive" />
              </button>
            </Badge>
          ))}
        </div>
        <div className="flex flex-wrap gap-1">
          {(projects.data ?? [])
            .filter((p) => !projIds.has(p.id))
            .slice(0, 6)
            .map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => void linkProject.mutateAsync(p.id)}
                className="flex items-center gap-0.5 rounded border px-1.5 py-0.5 text-[11px] text-muted-foreground hover:bg-muted hover:text-foreground"
              >
                <Plus className="size-2.5" />
                <span>{p.name}</span>
              </button>
            ))}
        </div>
      </div>

      <div className="space-y-1.5 border-t pt-2.5">
        <span className="flex items-center gap-1.5 font-medium text-muted-foreground">
          <Layers className="size-3.5" />
          关联技术词典
        </span>
        <div className="flex flex-wrap gap-1.5">
          {(linkedSkills.data ?? []).map((item) => (
            <Badge key={item.target_id} variant="outline" className="gap-1 font-normal">
              <button
                type="button"
                onClick={() => navigate(`/skills?drawer=${item.target_id}`)}
                className="hover:underline"
              >
                {item.title}
              </button>
              <button
                type="button"
                aria-label="解除技术关联"
                onClick={() => void unlinkSkill.mutateAsync(item.target_id)}
              >
                <Trash2 className="size-3 text-muted-foreground hover:text-destructive" />
              </button>
            </Badge>
          ))}
        </div>
        <div className="flex flex-wrap gap-1">
          {(skills.data ?? [])
            .filter((s) => !skillIds.has(s.skill.id))
            .slice(0, 8)
            .map((s) => (
              <button
                key={s.skill.id}
                type="button"
                onClick={() => void linkSkill.mutateAsync(s.skill.id)}
                className="flex items-center gap-0.5 rounded border px-1.5 py-0.5 text-[11px] text-muted-foreground hover:bg-muted hover:text-foreground"
              >
                <Plus className="size-2.5" />
                <span>{s.skill.name}</span>
              </button>
            ))}
        </div>
      </div>
      <div className="space-y-1.5 border-t pt-2.5">
        <span className="flex items-center gap-1.5 font-medium text-muted-foreground">
          <FolderPlus className="size-3.5" />
          加入学习专题
        </span>
        {(topics.data ?? []).length === 0 ? (
          <p className="text-[11px] text-muted-foreground">暂无进行中的专题，可前往「学习专题」新建。</p>
        ) : (
          <div className="flex items-center gap-1.5">
            <select
              aria-label="选择学习专题"
              className={`${SELECT_CLASS} min-w-0 flex-1`}
              value={selectedTopicId}
              onChange={(e) => setSelectedTopicId(e.target.value)}
            >
              <option value="">选择专题…</option>
              {(topics.data ?? []).map((t) => (
                <option key={t.id} value={t.id}>
                  {t.title}
                </option>
              ))}
            </select>
            <Button
              type="button"
              size="sm"
              variant="outline"
              disabled={!selectedTopicId || addToTopic.isPending}
              onClick={() => void addToTopic.mutateAsync(selectedTopicId)}
            >
              加入
            </Button>
          </div>
        )}
        {topicFeedback && (
          <p className="text-[11px] text-muted-foreground">
            已加入「
            <button
              type="button"
              onClick={() => navigate(`/topics/${topicFeedback.id}`)}
              className="text-foreground underline underline-offset-2 hover:text-primary"
            >
              {topicFeedback.title}
            </button>
            」
          </p>
        )}
        {linkError && <p className="text-[11px] text-destructive">{linkError}</p>}
      </div>
    </section>
  );
}
