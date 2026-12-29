import { useMemo, useState } from "react";
import { useSearchParams } from "react-router-dom";
import {
  BriefcaseBusiness,
  Columns3,
  List,
  NotebookText,
  Plus,
  Search,
} from "lucide-react";
import type { JobApplicationStatus, JobApplicationSummary } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { useDebouncedValue } from "@/hooks/use-debounced-value";
import { toIpcError } from "@/lib/ipc";
import { formatShortDate } from "@/lib/labels";
import { cn } from "@/lib/utils";
import { useJobApplications, useUpdateJobApplication } from "./api";
import {
  BOARD_STATUS_COLUMNS,
  IN_PROGRESS_STATUSES,
  JOB_STATUS_BADGE_CLASSES,
  JOB_STATUS_LABELS,
  JOB_STATUS_ORDER,
  loadCareerViewMode,
  saveCareerViewMode,
  type CareerViewMode,
} from "./career-labels";
import { ApplicationDrawer } from "./application-drawer";
import { CreateApplicationDialog } from "./create-application-dialog";

type StatBucket = "all" | "in_progress" | "interview" | "offer";
const ALL = "__all__";

/** 求职投递主视图：轻量统计筛选、搜索、「列表 / 状态看板」双视图切换与快捷流转。 */
export function CareerPage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const activeAppId = searchParams.get("app") ?? "";

  const [viewMode, setViewMode] = useState<CareerViewMode>(loadCareerViewMode);
  const [statBucket, setStatBucket] = useState<StatBucket>("all");
  const [searchText, setSearchText] = useState("");
  const debouncedSearch = useDebouncedValue(searchText, 200);
  const [statusFilter, setStatusFilter] = useState<JobApplicationStatus | typeof ALL>(ALL);
  const [channelFilter, setChannelFilter] = useState<string>(ALL);
  const [createOpen, setCreateOpen] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  // 拉取全量用于顶部统计与渠道选项，并复用同一份结果做前端组合筛选以保证计数实时一致
  const allAppsQuery = useJobApplications({});
  const filteredQuery = useJobApplications({
    query: debouncedSearch.trim() || null,
    status: statusFilter === ALL ? null : statusFilter,
    channel: channelFilter === ALL ? null : channelFilter,
  });
  const updateApp = useUpdateJobApplication();

  const allApps = useMemo(() => allAppsQuery.data ?? [], [allAppsQuery.data]);
  const rawFiltered = useMemo(() => filteredQuery.data ?? [], [filteredQuery.data]);

  const channels = useMemo(() => {
    const set = new Set<string>();
    for (const app of allApps) {
      if (app.channel.trim() !== "") {
        set.add(app.channel.trim());
      }
    }
    return Array.from(set).sort((a, b) => a.localeCompare(b, "zh-CN"));
  }, [allApps]);

  const stats = useMemo(() => {
    let inProgress = 0;
    let interview = 0;
    let offer = 0;
    for (const app of allApps) {
      if (IN_PROGRESS_STATUSES.has(app.status)) {
        inProgress += 1;
      }
      if (app.status === "interview") {
        interview += 1;
      }
      if (app.status === "offer") {
        offer += 1;
      }
    }
    return { total: allApps.length, inProgress, interview, offer };
  }, [allApps]);

  const visibleApps = useMemo(() => {
    return rawFiltered.filter((app) => {
      if (statBucket === "in_progress") {
        return IN_PROGRESS_STATUSES.has(app.status);
      }
      if (statBucket === "interview") {
        return app.status === "interview";
      }
      if (statBucket === "offer") {
        return app.status === "offer";
      }
      return true;
    });
  }, [rawFiltered, statBucket]);

  const openApp = (id: string) => {
    const next = new URLSearchParams(searchParams);
    next.set("app", id);
    setSearchParams(next);
  };

  const switchView = (mode: CareerViewMode) => {
    setViewMode(mode);
    saveCareerViewMode(mode);
  };

  const handleStatusChange = async (id: string, nextStatus: JobApplicationStatus) => {
    try {
      setActionError(null);
      await updateApp.mutateAsync({ id, input: { status: nextStatus } });
    } catch (err: unknown) {
      setActionError(toIpcError(err).message);
    }
  };

  const hasFilters =
    statBucket !== "all" ||
    searchText.trim() !== "" ||
    statusFilter !== ALL ||
    channelFilter !== ALL;

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header className="flex flex-col gap-3 border-b px-6 py-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-xl font-semibold tracking-tight">求职投递</h1>
            <p className="mt-0.5 text-xs text-muted-foreground">
              集中记录投递进展、关联项目与每轮面试情况，面经统一归入知识库管理
            </p>
          </div>
          <div className="flex items-center gap-2">
            <div className="inline-flex rounded-md border bg-muted/30 p-0.5">
              <button
                type="button"
                aria-label="列表视图"
                onClick={() => switchView("list")}
                className={cn(
                  "inline-flex items-center gap-1 rounded px-2.5 py-1 text-xs transition-colors",
                  viewMode === "list"
                    ? "bg-background font-medium text-foreground shadow-xs"
                    : "text-muted-foreground hover:text-foreground",
                )}
              >
                <List className="size-3.5" />
                列表
              </button>
              <button
                type="button"
                aria-label="状态看板"
                onClick={() => switchView("board")}
                className={cn(
                  "inline-flex items-center gap-1 rounded px-2.5 py-1 text-xs transition-colors",
                  viewMode === "board"
                    ? "bg-background font-medium text-foreground shadow-xs"
                    : "text-muted-foreground hover:text-foreground",
                )}
              >
                <Columns3 className="size-3.5" />
                看板
              </button>
            </div>
            <Button
              type="button"
              size="sm"
              data-quick-create
              onClick={() => setCreateOpen(true)}
            >
              <Plus className="size-3.5" />
              新建投递
            </Button>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2.5">
          <div className="flex flex-wrap items-center gap-1.5">
            {(
              [
                { key: "all", label: "全部", count: stats.total },
                { key: "in_progress", label: "流程中", count: stats.inProgress },
                { key: "interview", label: "面试中", count: stats.interview },
                { key: "offer", label: "Offer", count: stats.offer },
              ] as const
            ).map((item) => (
              <button
                key={item.key}
                type="button"
                onClick={() => setStatBucket(item.key)}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs transition-colors",
                  statBucket === item.key
                    ? "border-primary bg-primary/10 font-medium text-foreground"
                    : "bg-background text-muted-foreground hover:border-ring hover:text-foreground",
                )}
              >
                <span>{item.label}</span>
                <span className="tabular-nums opacity-80">{item.count}</span>
              </button>
            ))}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="relative">
              <Search className="pointer-events-none absolute top-2 left-2.5 size-3.5 text-muted-foreground" />
              <Input
                value={searchText}
                onChange={(e) => setSearchText(e.target.value)}
                placeholder="搜索公司、岗位、城市或备注…"
                className="h-8 w-56 pl-8 text-xs"
              />
            </div>

            <Select
              value={statusFilter}
              onValueChange={(v) => setStatusFilter(v as JobApplicationStatus | typeof ALL)}
            >
              <SelectTrigger aria-label="按状态筛选" className="h-8 min-w-28 text-xs">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value={ALL}>全部状态</SelectItem>
                {JOB_STATUS_ORDER.map((status) => (
                  <SelectItem key={status} value={status}>
                    {JOB_STATUS_LABELS[status]}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>

            {channels.length > 0 && (
              <Select value={channelFilter} onValueChange={setChannelFilter}>
                <SelectTrigger aria-label="按渠道筛选" className="h-8 min-w-28 text-xs">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value={ALL}>全部渠道</SelectItem>
                  {channels.map((ch) => (
                    <SelectItem key={ch} value={ch}>
                      {ch}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            )}

            {hasFilters && (
              <Button
                type="button"
                variant="ghost"
                size="xs"
                onClick={() => {
                  setStatBucket("all");
                  setSearchText("");
                  setStatusFilter(ALL);
                  setChannelFilter(ALL);
                }}
              >
                清除筛选
              </Button>
            )}
          </div>
        </div>

        {actionError !== null && (
          <p role="alert" className="text-xs text-destructive">
            {actionError}
          </p>
        )}
      </header>

      <div className="flex-1 overflow-auto p-6">
        {filteredQuery.isLoading ? (
          <div className="py-12 text-center text-xs text-muted-foreground">正在加载投递记录…</div>
        ) : filteredQuery.isError ? (
          <div className="py-12 text-center text-xs text-destructive">
            加载失败：{toIpcError(filteredQuery.error).message}
          </div>
        ) : visibleApps.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-3 rounded-lg border border-dashed py-16 text-center">
            <BriefcaseBusiness className="size-8 text-muted-foreground/60" />
            <div className="space-y-1">
              <p className="text-sm font-medium">
                {allApps.length === 0 ? "还没有投递记录" : "当前筛选下没有匹配的投递"}
              </p>
              <p className="text-xs text-muted-foreground">
                {allApps.length === 0
                  ? "记录目标岗位并勾选对应项目，约面后可直接核对所投简历并沉淀面经。"
                  : "调整关键词或状态条件后重试。"}
              </p>
            </div>
            {allApps.length === 0 && (
              <Button type="button" size="sm" onClick={() => setCreateOpen(true)}>
                <Plus className="size-3.5" />
                新建第一条投递
              </Button>
            )}
          </div>
        ) : viewMode === "list" ? (
          <CareerListTable
            items={visibleApps}
            activeAppId={activeAppId}
            onOpen={openApp}
            onStatusChange={handleStatusChange}
          />
        ) : (
          <CareerStatusBoard
            items={visibleApps}
            activeAppId={activeAppId}
            onOpen={openApp}
            onStatusChange={handleStatusChange}
          />
        )}
      </div>

      <ApplicationDrawer
        applicationId={activeAppId || null}
        onOpenChange={(open) => {
          if (!open) {
            const next = new URLSearchParams(searchParams);
            next.delete("app");
            setSearchParams(next, { replace: true });
          }
        }}
      />

      <CreateApplicationDialog
        open={createOpen}
        onOpenChange={setCreateOpen}
        onCreated={(created) => openApp(created.id)}
      />
    </div>
  );
}

function CareerListTable({
  items,
  activeAppId,
  onOpen,
  onStatusChange,
}: {
  items: JobApplicationSummary[];
  activeAppId: string;
  onOpen: (id: string) => void;
  onStatusChange: (id: string, next: JobApplicationStatus) => Promise<void>;
}) {
  return (
    <div className="overflow-x-auto rounded-lg border bg-card">
      <table className="w-full min-w-[780px] border-collapse text-left text-xs">
        <thead className="border-b bg-muted/40 text-muted-foreground">
          <tr>
            <th className="px-3.5 py-2.5 font-medium">公司与岗位</th>
            <th className="w-32 px-3 py-2.5 font-medium">当前状态</th>
            <th className="px-3 py-2.5 font-medium">关联项目</th>
            <th className="w-32 px-3 py-2.5 font-medium">最新轮次</th>
            <th className="px-3 py-2.5 font-medium">所投简历备注</th>
            <th className="w-24 px-3 py-2.5 font-medium">渠道</th>
            <th className="w-28 px-3.5 py-2.5 font-medium">投递日期</th>
          </tr>
        </thead>
        <tbody className="divide-y">
          {items.map((item) => (
            <tr
              key={item.id}
              onClick={() => onOpen(item.id)}
              className={cn(
                "cursor-pointer transition-colors hover:bg-muted/40",
                item.id === activeAppId && "bg-primary/5",
              )}
            >
              <td className="px-3.5 py-2.5">
                <div className="font-medium text-foreground">{item.company}</div>
                <div className="mt-0.5 flex items-center gap-1.5 text-muted-foreground">
                  <span className="truncate">{item.role_title}</span>
                  {item.city && <span className="shrink-0 opacity-75">· {item.city}</span>}
                </div>
              </td>
              <td
                className="px-3 py-2.5"
                onClick={(e) => {
                  e.stopPropagation();
                }}
              >
                <Select
                  value={item.status}
                  onValueChange={(next) =>
                    void onStatusChange(item.id, next as JobApplicationStatus)
                  }
                >
                  <SelectTrigger
                    aria-label={`${item.company} 状态`}
                    className={cn(
                      "h-7 min-w-24 border px-2 text-[11px]",
                      JOB_STATUS_BADGE_CLASSES[item.status],
                    )}
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {JOB_STATUS_ORDER.map((status) => (
                      <SelectItem key={status} value={status}>
                        {JOB_STATUS_LABELS[status]}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </td>
              <td className="px-3 py-2.5">
                {item.projects.length === 0 ? (
                  <span className="text-muted-foreground/70">—</span>
                ) : (
                  <div className="flex flex-wrap gap-1">
                    {item.projects.map((p) => (
                      <Badge
                        key={p.project_id}
                        variant="secondary"
                        className="max-w-36 truncate text-[10px] font-normal"
                      >
                        {p.project_name}
                      </Badge>
                    ))}
                  </div>
                )}
              </td>
              <td className="px-3 py-2.5">
                {item.latest_round ? (
                  <div className="flex items-center gap-1.5">
                    <span className="font-medium text-foreground">{item.latest_round}</span>
                    {item.note_count > 0 && (
                      <span className="inline-flex items-center gap-0.5 text-[10px] text-muted-foreground">
                        <NotebookText className="size-3" />
                        {item.note_count}
                      </span>
                    )}
                  </div>
                ) : (
                  <span className="text-muted-foreground/70">—</span>
                )}
              </td>
              <td className="max-w-48 truncate px-3 py-2.5 text-muted-foreground">
                {item.resume_note || "—"}
              </td>
              <td className="truncate px-3 py-2.5 text-muted-foreground">
                {item.channel || "—"}
              </td>
              <td className="px-3.5 py-2.5 tabular-nums text-muted-foreground">
                {item.applied_on ? formatShortDate(item.applied_on) : "—"}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function CareerStatusBoard({
  items,
  activeAppId,
  onOpen,
  onStatusChange,
}: {
  items: JobApplicationSummary[];
  activeAppId: string;
  onOpen: (id: string) => void;
  onStatusChange: (id: string, next: JobApplicationStatus) => Promise<void>;
}) {
  const columns = BOARD_STATUS_COLUMNS.map((status) => ({
    status,
    cards: items.filter((item) => item.status === status),
  })).filter((col) => col.cards.length > 0 || IN_PROGRESS_STATUSES.has(col.status));

  return (
    <div className="flex h-full min-h-[420px] gap-3 overflow-x-auto pb-2">
      {columns.map((col) => (
        <section
          key={col.status}
          className="flex w-72 shrink-0 flex-col rounded-lg border bg-muted/20"
        >
          <div className="flex items-center justify-between border-b px-3 py-2">
            <Badge
              variant="outline"
              className={cn("text-[11px] font-medium", JOB_STATUS_BADGE_CLASSES[col.status])}
            >
              {JOB_STATUS_LABELS[col.status]}
            </Badge>
            <span className="text-[11px] tabular-nums text-muted-foreground">
              {col.cards.length}
            </span>
          </div>
          <div className="flex flex-1 flex-col gap-2 overflow-y-auto p-2">
            {col.cards.length === 0 ? (
              <p className="px-2 py-6 text-center text-[11px] text-muted-foreground/70">暂无记录</p>
            ) : (
              col.cards.map((card) => (
                <div
                  key={card.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => onOpen(card.id)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onOpen(card.id);
                    }
                  }}
                  className={cn(
                    "flex cursor-pointer flex-col gap-2 rounded-md border bg-card p-3 text-xs shadow-xs transition-colors hover:border-ring",
                    card.id === activeAppId && "border-primary ring-1 ring-primary/40",
                  )}
                >
                  <div>
                    <div className="font-medium text-foreground">{card.company}</div>
                    <div className="mt-0.5 truncate text-muted-foreground">{card.role_title}</div>
                  </div>
                  {card.projects.length > 0 && (
                    <div className="flex flex-wrap gap-1">
                      {card.projects.map((p) => (
                        <Badge
                          key={p.project_id}
                          variant="secondary"
                          className="max-w-36 truncate text-[10px] font-normal"
                        >
                          {p.project_name}
                        </Badge>
                      ))}
                    </div>
                  )}
                  <div className="flex items-center justify-between gap-2 pt-0.5">
                    <div className="flex min-w-0 items-center gap-1.5 text-[11px] text-muted-foreground">
                      {card.latest_round && (
                        <span className="truncate font-medium text-foreground/85">
                          {card.latest_round}
                        </span>
                      )}
                      {card.note_count > 0 && (
                        <span className="inline-flex shrink-0 items-center gap-0.5">
                          <NotebookText className="size-3" />
                          {card.note_count}
                        </span>
                      )}
                    </div>
                    <div
                      onClick={(e) => {
                        e.stopPropagation();
                      }}
                    >
                      <Select
                        value={card.status}
                        onValueChange={(next) =>
                          void onStatusChange(card.id, next as JobApplicationStatus)
                        }
                      >
                        <SelectTrigger
                          aria-label={`${card.company} 状态流转`}
                          className="h-6 min-w-20 px-1.5 text-[10px]"
                        >
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          {JOB_STATUS_ORDER.map((status) => (
                            <SelectItem key={status} value={status}>
                              {JOB_STATUS_LABELS[status]}
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                    </div>
                  </div>
                </div>
              ))
            )}
          </div>
        </section>
      ))}
    </div>
  );
}
