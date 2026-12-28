import { useEffect, useState, type FormEvent } from "react";
import { SlidingNumber } from "@animate-ui/react/primitives/texts/sliding-number";
import { useSearchParams } from "react-router-dom";
import { Bug, Plus, Star } from "lucide-react";
import type { PitfallSeverity, PitfallStatus } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useProjects } from "@/features/projects/api";
import { useSkills } from "@/features/skills/api";
import { toIpcError } from "@/lib/ipc";
import {
  formatShortDate,
  PITFALL_SEVERITY_LABELS,
  PITFALL_STATUS_LABELS,
  SELECT_CLASS,
} from "@/lib/labels";
import { useCreatePitfall, usePitfalls, useUpdatePitfall } from "./api";
import { PitfallDrawer } from "./pitfall-drawer";

const NEXT_STATUS: Record<PitfallStatus, PitfallStatus> = {
  open: "workaround",
  workaround: "solved",
  solved: "open",
};

/** 一级导航「全局踩坑库」：跨项目多维组合过滤 + 独立极速创建 + 右侧渐进编辑抽屉。 */
export function GlobalPitfallsPage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const [projectFilter, setProjectFilter] = useState("");
  const [skillFilter, setSkillFilter] = useState("");
  const [statusFilter, setStatusFilter] = useState<PitfallStatus | "">("");
  const [severityFilter, setSeverityFilter] = useState<PitfallSeverity | "">("");
  const [quickTitle, setQuickTitle] = useState("");
  const [activeId, setActiveId] = useState<string | null>(searchParams.get("drawer"));
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const drawer = searchParams.get("drawer");
    if (drawer) {
      setActiveId(drawer);
    }
  }, [searchParams]);

  const projects = useProjects();
  const skills = useSkills();
  const pitfalls = usePitfalls({
    project_id: projectFilter !== "" && projectFilter !== "__none__" ? projectFilter : null,
    unassigned_only: projectFilter === "__none__",
    skill_id: skillFilter === "" ? null : skillFilter,
    status: statusFilter === "" ? null : statusFilter,
    severity: severityFilter === "" ? null : severityFilter,
  });
  const createPitfall = useCreatePitfall();
  const updatePitfall = useUpdatePitfall();

  const submitQuick = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = quickTitle.trim();
    if (trimmed === "" || createPitfall.isPending) {
      return;
    }
    try {
      setError(null);
      const created = await createPitfall.mutateAsync({
        title: trimmed,
        project_id:
          projectFilter !== "" && projectFilter !== "__none__" ? projectFilter : null,
        skill_ids: skillFilter !== "" ? [skillFilter] : [],
      });
      setQuickTitle("");
      setActiveId(created.id);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <div className="flex flex-1 flex-col gap-4 overflow-y-auto p-6">
      <header className="flex items-baseline justify-between">
        <div className="flex items-baseline gap-3">
          <h1 className="text-xl font-semibold tracking-tight">全局踩坑库</h1>
          {pitfalls.data !== undefined && (
            <span className="inline-flex items-baseline gap-1 text-xs text-muted-foreground tabular-nums">
              <SlidingNumber number={pitfalls.data.length} initiallyStable />
              <span>条记录</span>
            </span>
          )}
        </div>
      </header>

      <div className="flex flex-wrap items-center gap-2">
        <form onSubmit={submitQuick} className="flex min-w-64 flex-1 max-w-md gap-2">
          <Input
            data-quick-create
            value={quickTitle}
            onChange={(e) => setQuickTitle(e.target.value)}
            placeholder="极速记一条排错记录，回车即建…"
            aria-label="新踩坑标题"
          />
          <Button type="submit" size="sm" disabled={quickTitle.trim() === "" || createPitfall.isPending}>
            <Plus className="size-4" />
            记录
          </Button>
        </form>

        <select className={SELECT_CLASS} value={projectFilter} onChange={(e) => setProjectFilter(e.target.value)}>
          <option value="">全部项目</option>
          <option value="__none__">无归属（独立排错）</option>
          {projects.data?.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
        <select className={SELECT_CLASS} value={skillFilter} onChange={(e) => setSkillFilter(e.target.value)}>
          <option value="">全部技术栈</option>
          {skills.data?.map((item) => (
            <option key={item.skill.id} value={item.skill.id}>
              {item.skill.name}
            </option>
          ))}
        </select>
        <select
          className={SELECT_CLASS}
          value={statusFilter}
          onChange={(e) => setStatusFilter(e.target.value as PitfallStatus | "")}
        >
          <option value="">全部状态</option>
          {(Object.keys(PITFALL_STATUS_LABELS) as PitfallStatus[]).map((s) => (
            <option key={s} value={s}>
              {PITFALL_STATUS_LABELS[s]}
            </option>
          ))}
        </select>
        <select
          className={SELECT_CLASS}
          value={severityFilter}
          onChange={(e) => setSeverityFilter(e.target.value as PitfallSeverity | "")}
        >
          <option value="">全部严重度</option>
          {(Object.keys(PITFALL_SEVERITY_LABELS) as PitfallSeverity[]).map((s) => (
            <option key={s} value={s}>
              {PITFALL_SEVERITY_LABELS[s]}
            </option>
          ))}
        </select>
      </div>

      {error !== null && <p className="text-xs text-destructive">{error}</p>}
      {pitfalls.data?.length === 0 && (
        <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed p-10 text-muted-foreground">
          <Bug className="size-8" />
          <p className="text-sm">没有匹配的踩坑记录。</p>
        </div>
      )}

      <ul className="divide-y rounded-lg border bg-card">
        {pitfalls.data?.map((item) => (
          <li key={item.id} className="flex items-center justify-between gap-3 px-4 py-3 hover:bg-muted/30">
            <button
              type="button"
              onClick={() => setActiveId(item.id)}
              className="flex min-w-0 flex-1 flex-col gap-1 text-left"
            >
              <span className="inline-flex items-center gap-1.5 truncate text-sm font-medium">
                {item.is_interview_focus && (
                  <Star className="size-3.5 shrink-0 fill-amber-400 text-amber-500" />
                )}
                <span className="truncate">{item.title}</span>
              </span>
              <div className="flex flex-wrap items-center gap-2 text-[11px] text-muted-foreground">
                <span>{item.project_name ?? "独立排错"}</span>
                <span>· 严重度 {PITFALL_SEVERITY_LABELS[item.severity]}</span>
                {item.skills.map((s) => (
                  <span key={s.skill_id} className="rounded bg-muted px-1.5 py-0.5">
                    {s.name}
                  </span>
                ))}
                <span>· {formatShortDate(item.updated_at)}</span>
              </div>
            </button>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              onClick={() =>
                updatePitfall.mutate(
                  { id: item.id, input: { status: NEXT_STATUS[item.status] } },
                  { onError: (err) => setError(toIpcError(err).message) },
                )
              }
            >
              <Badge variant={item.status === "solved" ? "default" : "secondary"}>
                {PITFALL_STATUS_LABELS[item.status]}
              </Badge>
            </Button>
          </li>
        ))}
      </ul>

      <PitfallDrawer
        pitfallId={activeId}
        showProjectLink
        onOpenChange={(open) => {
          if (!open) {
            setActiveId(null);
            if (searchParams.has("drawer")) {
              const next = new URLSearchParams(searchParams);
              next.delete("drawer");
              setSearchParams(next, { replace: true });
            }
          }
        }}
      />
    </div>
  );
}
