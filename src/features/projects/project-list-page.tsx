import { useState, type FormEvent } from "react";
import { SlidingNumber } from "@animate-ui/react/primitives/texts/sliding-number";
import { motion } from "motion/react";
import { Link } from "react-router-dom";
import {
  Bug,
  FolderKanban,
  FolderSearch,
  GitBranch,
  LayoutGrid,
  List,
  Pin,
  Plus,
  Sparkles,
} from "lucide-react";
import type { ProjectKind, ProjectSort, ProjectStatus } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { SpotlightItem } from "@/components/ui/spotlight-card";
import { useSkills } from "@/features/skills/api";
import { toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { formatShortDate } from "@/lib/labels";
import { useCreateProject, useProjectCards, useUpdateProject } from "./api";
import { ImportFolderDialog } from "./import-folder-dialog";
import { loadProjectHub } from "./load-project-hub";
import { PROJECT_KIND_LABELS, PROJECT_STATUS_LABELS } from "./project-labels";

type ViewMode = "grid" | "list";

/** 下拉组件不允许空字符串取值，用它表示「不限」。 */
const ALL = "all";

/** 项目档案列表页：卡片网格/紧凑列表切换、多维筛选栏、置顶管理与极速新建。 */
export function ProjectListPage() {
  const [view, setView] = useState<ViewMode>("grid");
  const [statusFilter, setStatusFilter] = useState<ProjectStatus | typeof ALL>(ALL);
  const [kindFilter, setKindFilter] = useState<ProjectKind | typeof ALL>(ALL);
  const [skillFilter, setSkillFilter] = useState<string>(ALL);
  const [sort, setSort] = useState<ProjectSort>("updated_desc");
  const [quickName, setQuickName] = useState("");
  const [dialogOpen, setDialogOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);

  const [newName, setNewName] = useState("");
  const [newSummary, setNewSummary] = useState("");
  const [newStatus, setNewStatus] = useState<ProjectStatus>("active");
  const [newKind, setNewKind] = useState<ProjectKind>("personal");

  const skills = useSkills();
  const cards = useProjectCards({
    status: statusFilter === ALL ? null : statusFilter,
    kind: kindFilter === ALL ? null : kindFilter,
    skill_id: skillFilter === ALL ? null : skillFilter,
    sort,
  });
  const createProject = useCreateProject();
  const updateProject = useUpdateProject();

  const submitQuick = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = quickName.trim();
    if (trimmed === "" || createProject.isPending) {
      return;
    }
    try {
      await createProject.mutateAsync({ name: trimmed });
      setQuickName("");
      setFormError(null);
    } catch (err: unknown) {
      setFormError(toIpcError(err).message);
    }
  };

  const submitDialog = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = newName.trim();
    if (trimmed === "" || createProject.isPending) {
      return;
    }
    try {
      await createProject.mutateAsync({
        name: trimmed,
        summary: newSummary.trim(),
        status: newStatus,
        kind: newKind,
      });
      setNewName("");
      setNewSummary("");
      setDialogOpen(false);
      setFormError(null);
    } catch (err: unknown) {
      setFormError(toIpcError(err).message);
    }
  };

  const hasFilters = statusFilter !== ALL || kindFilter !== ALL || skillFilter !== ALL;

  const clearFilters = () => {
    setStatusFilter(ALL);
    setKindFilter(ALL);
    setSkillFilter(ALL);
  };

  return (
    <div className="flex flex-1 flex-col gap-4 overflow-y-auto p-6">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-baseline gap-3">
          <h1 className="text-xl font-semibold tracking-tight">项目档案</h1>
          {cards.data !== undefined && (
            <span className="inline-flex items-baseline gap-1 text-xs text-muted-foreground tabular-nums">
              <SlidingNumber number={cards.data.length} initiallyStable />
              <span>个项目</span>
            </span>
          )}
        </div>
        <div className="flex items-center gap-2">
          <div className="inline-flex rounded-md border bg-muted/40 p-0.5">
            {(
              [
                { id: "grid" as const, label: "卡片视图", Icon: LayoutGrid },
                { id: "list" as const, label: "列表视图", Icon: List },
              ] as const
            ).map(({ id, label, Icon }) => {
              const active = view === id;
              return (
                <button
                  key={id}
                  type="button"
                  aria-label={label}
                  aria-pressed={active}
                  onClick={() => setView(id)}
                  className="relative inline-flex size-6 items-center justify-center rounded-sm text-muted-foreground transition-colors hover:text-foreground"
                >
                  {active && (
                    <motion.span
                      layoutId="project-view-toggle"
                      transition={{ type: "spring", stiffness: 500, damping: 38 }}
                      className="absolute inset-0 rounded-sm bg-background shadow-xs"
                    />
                  )}
                  <Icon className="relative z-10 size-3.5" />
                </button>
              );
            })}
          </div>
          <Button variant="outline" size="sm" onClick={() => setImportOpen(true)}>
            <FolderSearch className="size-4" />
            导入文件夹
          </Button>
          <Button size="sm" data-quick-create onClick={() => setDialogOpen(true)}>
            <Plus className="size-4" />
            新建项目
          </Button>
        </div>
      </header>

      <div className="flex flex-wrap items-center gap-2">
        <form onSubmit={submitQuick} className="flex min-w-64 flex-1 max-w-md gap-2">
          <Input
            value={quickName}
            onChange={(event) => setQuickName(event.target.value)}
            placeholder="项目名称，回车创建"
            aria-label="项目名称"
          />
          <Button type="submit" variant="secondary" disabled={createProject.isPending || quickName.trim() === ""}>
            创建
          </Button>
        </form>

        <div className="flex flex-wrap items-center gap-2">
          <Select
            value={statusFilter}
            onValueChange={(value) => setStatusFilter(value as ProjectStatus | typeof ALL)}
          >
            <SelectTrigger className="min-w-24" aria-label="按状态筛选">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL}>全部状态</SelectItem>
              {(Object.keys(PROJECT_STATUS_LABELS) as ProjectStatus[]).map((s) => (
                <SelectItem key={s} value={s}>
                  {PROJECT_STATUS_LABELS[s]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Select
            value={kindFilter}
            onValueChange={(value) => setKindFilter(value as ProjectKind | typeof ALL)}
          >
            <SelectTrigger className="min-w-24" aria-label="按定位筛选">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL}>全部定位</SelectItem>
              {(Object.keys(PROJECT_KIND_LABELS) as ProjectKind[]).map((k) => (
                <SelectItem key={k} value={k}>
                  {PROJECT_KIND_LABELS[k]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Select value={skillFilter} onValueChange={setSkillFilter}>
            <SelectTrigger className="min-w-28" aria-label="按技术栈筛选">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value={ALL}>全部技术栈</SelectItem>
              {skills.data?.map((item) => (
                <SelectItem key={item.skill.id} value={item.skill.id}>
                  {item.skill.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <Select value={sort} onValueChange={(value) => setSort(value as ProjectSort)}>
            <SelectTrigger className="min-w-24" aria-label="排序方式">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="updated_desc">最近更新</SelectItem>
              <SelectItem value="created_desc">最近创建</SelectItem>
            </SelectContent>
          </Select>

          {hasFilters && (
            <Button variant="ghost" size="xs" onClick={clearFilters}>
              清空筛选
            </Button>
          )}
        </div>
      </div>

      {formError !== null && (
        <p role="alert" className="text-sm text-destructive">
          操作失败：{formError}
        </p>
      )}
      {cards.isPending && (
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3" aria-busy="true">
          {[0, 1, 2].map((idx) => (
            <div key={idx} className="flex flex-col gap-3 rounded-lg border bg-card p-4">
              <div className="flex items-center justify-between gap-2">
                <Skeleton className="h-4 w-32" />
                <Skeleton className="h-5 w-14 rounded-full" />
              </div>
              <Skeleton className="h-3.5 w-full" />
              <Skeleton className="h-3.5 w-2/3" />
              <div className="mt-1 flex gap-1.5">
                <Skeleton className="h-5 w-12" />
                <Skeleton className="h-5 w-14" />
              </div>
            </div>
          ))}
        </div>
      )}
      {cards.isError && (
        <p role="alert" className="text-sm text-destructive">
          项目列表加载失败：{toIpcError(cards.error).message}
        </p>
      )}

      {cards.data?.length === 0 && (
        <div className="flex flex-col items-center gap-3 rounded-lg border border-dashed px-6 py-14 text-center">
          <FolderKanban className="size-8 text-muted-foreground" />
          <p className="text-sm font-medium">
            {hasFilters ? "没有符合条件的项目" : "还没有项目"}
          </p>
          {hasFilters ? (
            <Button variant="outline" size="sm" onClick={clearFilters}>
              清空筛选
            </Button>
          ) : (
            <Button size="sm" onClick={() => setDialogOpen(true)}>
              <Plus className="size-4" />
              新建项目
            </Button>
          )}
        </div>
      )}

      {cards.data && cards.data.length > 0 && view === "grid" && (
        <ul className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
          {cards.data.map(({ project, skills: badges, pitfall_count, decision_count, harvest_count }) => {
            const visible = badges.slice(0, 5);
            const overflow = badges.length - visible.length;
            return (
              <SpotlightItem
                key={project.id}
                className="group flex flex-col gap-2.5 p-4"
                onPointerMove={loadProjectHub}
              >
                <div className="flex items-start justify-between gap-2">
                  <Link
                    to={`/projects/${project.id}`}
                    className="flex min-w-0 flex-1 items-center gap-1.5 font-medium hover:underline"
                    onFocus={loadProjectHub}
                    onPointerDown={loadProjectHub}
                  >
                    {project.pinned && <Pin className="size-3.5 shrink-0 text-amber-500" />}
                    <span className="truncate">{project.name}</span>
                  </Link>
                  <div className="flex shrink-0 items-center gap-1">
                    <Button
                      variant="ghost"
                      size="icon-xs"
                      title={project.pinned ? "取消置顶" : "置顶项目"}
                      aria-label={project.pinned ? "取消置顶" : "置顶项目"}
                      className={cn(
                        "opacity-0 group-hover:opacity-100 focus-visible:opacity-100",
                        project.pinned && "text-amber-500",
                      )}
                      onClick={() =>
                        updateProject.mutate(
                          { id: project.id, input: { pinned: !project.pinned } },
                          { onError: (err) => setFormError(toIpcError(err).message) },
                        )
                      }
                    >
                      <Pin className="size-3" />
                    </Button>
                    <Badge variant={project.status === "active" ? "default" : "secondary"}>
                      {PROJECT_STATUS_LABELS[project.status]}
                    </Badge>
                  </div>
                </div>

                {project.summary !== "" && (
                  <p className="line-clamp-2 text-xs text-muted-foreground">{project.summary}</p>
                )}

                {visible.length > 0 && (
                  <div className="flex flex-wrap gap-1">
                    {visible.map((badge) => (
                      <span
                        key={badge.skill_id}
                        className="inline-flex items-center gap-1 rounded-md border bg-muted/50 px-1.5 py-0.5 text-[11px]"
                      >
                        {badge.color && (
                          <span
                            className="size-1.5 rounded-full"
                            style={{ backgroundColor: badge.color }}
                          />
                        )}
                        {badge.name}
                      </span>
                    ))}
                    {overflow > 0 && (
                      <span className="rounded-md bg-muted px-1.5 py-0.5 text-[11px] text-muted-foreground">
                        +{overflow}
                      </span>
                    )}
                  </div>
                )}

                <div className="mt-auto flex items-center justify-between pt-1 text-[11px] text-muted-foreground tabular-nums">
                  <div className="flex items-center gap-3">
                    <span className="inline-flex items-center gap-1" title="踩坑数">
                      <Bug className="size-3" />
                      <SlidingNumber number={pitfall_count} initiallyStable />
                    </span>
                    <span className="inline-flex items-center gap-1" title="架构决策数">
                      <GitBranch className="size-3" />
                      <SlidingNumber number={decision_count} initiallyStable />
                    </span>
                    <span className="inline-flex items-center gap-1" title="收获数">
                      <Sparkles className="size-3" />
                      <SlidingNumber number={harvest_count} initiallyStable />
                    </span>
                  </div>
                  <span>
                    {PROJECT_KIND_LABELS[project.kind]} · {formatShortDate(project.updated_at)}
                  </span>
                </div>
              </SpotlightItem>
            );
          })}
        </ul>
      )}

      {cards.data && cards.data.length > 0 && view === "list" && (
        <div className="overflow-x-auto rounded-lg border bg-card">
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b bg-muted/40 text-left text-xs text-muted-foreground">
                <th className="px-4 py-2 font-medium">项目</th>
                <th className="px-3 py-2 font-medium">状态</th>
                <th className="px-3 py-2 font-medium">定位</th>
                <th className="px-3 py-2 font-medium">技术栈</th>
                <th className="px-3 py-2 font-medium">资产</th>
                <th className="px-3 py-2 font-medium">最近更新</th>
              </tr>
            </thead>
            <tbody className="divide-y">
              {cards.data.map(({ project, skills: badges, pitfall_count, decision_count, harvest_count }) => (
                <tr key={project.id} className="hover:bg-muted/30" onPointerMove={loadProjectHub}>
                  <td className="px-4 py-2.5">
                    <Link
                      to={`/projects/${project.id}`}
                      className="inline-flex items-center gap-1.5 font-medium hover:underline"
                      onFocus={loadProjectHub}
                      onPointerDown={loadProjectHub}
                    >
                      {project.pinned && <Pin className="size-3 text-amber-500" />}
                      {project.name}
                    </Link>
                    {project.summary !== "" && (
                      <p className="max-w-md truncate text-xs text-muted-foreground">{project.summary}</p>
                    )}
                  </td>
                  <td className="px-3 py-2.5">
                    <Badge variant={project.status === "active" ? "default" : "secondary"}>
                      {PROJECT_STATUS_LABELS[project.status]}
                    </Badge>
                  </td>
                  <td className="px-3 py-2.5 text-xs text-muted-foreground">
                    {PROJECT_KIND_LABELS[project.kind]}
                  </td>
                  <td className="px-3 py-2.5 text-xs text-muted-foreground">
                    {badges.slice(0, 3).map((b) => b.name).join("、")}
                    {badges.length > 3 ? ` +${badges.length - 3}` : ""}
                  </td>
                  <td className="px-3 py-2.5 text-xs text-muted-foreground">
                    踩坑 {pitfall_count} · 决策 {decision_count} · 收获 {harvest_count}
                  </td>
                  <td className="px-3 py-2.5 text-xs text-muted-foreground">
                    {formatShortDate(project.updated_at)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>新建项目</DialogTitle>
          </DialogHeader>
          <form onSubmit={submitDialog} className="flex flex-col gap-3">
            <div className="flex flex-col gap-1">
              <Label htmlFor="new-project-name">项目名称 *</Label>
              <Input
                id="new-project-name"
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder="例如：Atlas 桌面资产库"
                required
              />
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="new-project-summary">一句话简介</Label>
              <Input
                id="new-project-summary"
                value={newSummary}
                onChange={(e) => setNewSummary(e.target.value)}
                placeholder="这个项目是做什么的"
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div className="flex flex-col gap-1">
                <Label htmlFor="new-project-status">状态</Label>
                <Select
                  value={newStatus}
                  onValueChange={(value) => setNewStatus(value as ProjectStatus)}
                >
                  <SelectTrigger id="new-project-status" className="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {(Object.keys(PROJECT_STATUS_LABELS) as ProjectStatus[]).map((s) => (
                      <SelectItem key={s} value={s}>
                        {PROJECT_STATUS_LABELS[s]}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              <div className="flex flex-col gap-1">
                <Label htmlFor="new-project-kind">定位</Label>
                <Select value={newKind} onValueChange={(value) => setNewKind(value as ProjectKind)}>
                  <SelectTrigger id="new-project-kind" className="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {(Object.keys(PROJECT_KIND_LABELS) as ProjectKind[]).map((k) => (
                      <SelectItem key={k} value={k}>
                        {PROJECT_KIND_LABELS[k]}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
            </div>
            <DialogFooter className="pt-2 sm:justify-between">
              <Button
                type="button"
                variant="ghost"
                size="sm"
                onClick={() => {
                  setDialogOpen(false);
                  setImportOpen(true);
                }}
              >
                <FolderSearch className="size-3.5" />
                改为导入文件夹
              </Button>
              <div className="flex gap-2">
                <Button type="button" variant="outline" onClick={() => setDialogOpen(false)}>
                  取消
                </Button>
                <Button type="submit" disabled={createProject.isPending || newName.trim() === ""}>
                  创建项目
                </Button>
              </div>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <ImportFolderDialog open={importOpen} onOpenChange={setImportOpen} />
    </div>
  );
}
