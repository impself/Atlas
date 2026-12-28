import { useEffect, useState, type FormEvent } from "react";
import { useLocation, useSearchParams } from "react-router-dom";
import { Plus, Star } from "lucide-react";
import type { PitfallStatus } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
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

interface ProjectPitfallsTabProps {
  projectId: string;
  initialDrawerId?: string | null;
}

export function ProjectPitfallsTab({ projectId, initialDrawerId }: ProjectPitfallsTabProps) {
  const location = useLocation();
  const [searchParams, setSearchParams] = useSearchParams();
  const [statusFilter, setStatusFilter] = useState<PitfallStatus | "">("");
  const [focusOnly, setFocusOnly] = useState(false);
  const [quickTitle, setQuickTitle] = useState("");
  const [activeId, setActiveId] = useState<string | null>(initialDrawerId ?? null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (initialDrawerId) {
      setActiveId(initialDrawerId);
    }
  }, [initialDrawerId]);

  const pitfalls = usePitfalls({
    project_id: projectId,
    status: statusFilter === "" ? null : statusFilter,
    interview_focus_only: focusOnly,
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
        project_id: projectId,
        title: trimmed,
      });
      setQuickTitle("");
      setActiveId(created.id);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <form onSubmit={submitQuick} className="flex min-w-64 flex-1 max-w-xl gap-2">
          <Input
            autoFocus={location.state?.focusQuickCreate === true}
            data-quick-create
            value={quickTitle}
            onChange={(e) => setQuickTitle(e.target.value)}
            placeholder="记下踩坑标题，回车 3 秒建立 open 单…"
            aria-label="新踩坑标题"
          />
          <Button type="submit" size="sm" disabled={quickTitle.trim() === "" || createPitfall.isPending}>
            <Plus className="size-4" />
            新建
          </Button>
        </form>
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
        <Button
          type="button"
          variant={focusOnly ? "secondary" : "outline"}
          size="sm"
          onClick={() => setFocusOnly((v) => !v)}
        >
          <Star className={`size-3.5 ${focusOnly ? "fill-amber-400 text-amber-500" : ""}`} />
          面试重点
        </Button>
      </div>

      {error !== null && <p className="text-xs text-destructive">{error}</p>}
      {pitfalls.data?.length === 0 && (
        <div className="rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">
          暂无踩坑记录。遇到报错先写标题，根因与解法可以稍后渐进补全。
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
                <span>严重度：{PITFALL_SEVERITY_LABELS[item.severity]}</span>
                {item.skills.map((s) => (
                  <span key={s.skill_id} className="rounded bg-muted px-1.5 py-0.5">
                    {s.name}
                  </span>
                ))}
                <span>更新 {formatShortDate(item.updated_at)}</span>
              </div>
            </button>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              title="点击切换解决状态"
              onClick={() =>
                updatePitfall.mutate(
                  {
                    id: item.id,
                    input: { status: NEXT_STATUS[item.status] },
                  },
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
