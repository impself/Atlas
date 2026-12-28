import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { SlidingNumber } from "@animate-ui/react/primitives/texts/sliding-number";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Layers, Merge, Plus, Trash2 } from "lucide-react";
import type { SkillCategory, SkillProficiency, SkillSummary } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { trackSpotlightPointer } from "@/components/ui/spotlight-card";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { toIpcError } from "@/lib/ipc";
import {
  PITFALL_STATUS_LABELS,
  SELECT_CLASS,
  SKILL_CATEGORY_LABELS,
  SKILL_CATEGORY_ORDER,
  SKILL_PROFICIENCY_LABELS,
} from "@/lib/labels";
import {
  useCreateSkill,
  useDeleteSkill,
  useMergeSkills,
  useSkillEvidence,
  useSkills,
  useUpdateSkill,
} from "./api";

/** 一级导航「技术栈词典」：分类展示、实战证据反查抽屉、别名管理与事务化技能合并。 */
export function SkillsPage() {
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const skills = useSkills();
  const createSkill = useCreateSkill();
  const updateSkill = useUpdateSkill();
  const deleteSkill = useDeleteSkill();
  const mergeSkills = useMergeSkills();

  const [newName, setNewName] = useState("");
  const [newCategory, setNewCategory] = useState<SkillCategory>("backend");
  const [activeId, setActiveId] = useState<string | null>(searchParams.get("drawer"));
  const [editName, setEditName] = useState("");
  const [editAliases, setEditAliases] = useState("");
  const [editCategory, setEditCategory] = useState<SkillCategory>("other");
  const [editProficiency, setEditProficiency] = useState<SkillProficiency>("learning");
  const [editColor, setEditColor] = useState("");
  const [mergeOpen, setMergeOpen] = useState(false);
  const [mergeTargetId, setMergeTargetId] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [savedNotice, setSavedNotice] = useState(false);

  useEffect(() => {
    const drawer = searchParams.get("drawer");
    if (drawer) {
      setActiveId(drawer);
    }
  }, [searchParams]);

  const evidence = useSkillEvidence(activeId);

  const hydratedIdRef = useRef<string | null>(null);
  const loadedSkill = evidence.data?.skill ?? null;
  useEffect(() => {
    if (!loadedSkill) {
      hydratedIdRef.current = null;
      return;
    }
    if (hydratedIdRef.current !== loadedSkill.id) {
      hydratedIdRef.current = loadedSkill.id;
      setEditName(loadedSkill.name);
      setEditAliases(loadedSkill.aliases.join(", "));
      setEditCategory(loadedSkill.category);
      setEditProficiency(loadedSkill.proficiency);
      setEditColor(loadedSkill.color ?? "");
      setError(null);
      setSavedNotice(false);
    }
  }, [loadedSkill]);

  const grouped = useMemo(() => {
    const map = new Map<SkillCategory, SkillSummary[]>();
    for (const item of skills.data ?? []) {
      const bucket = map.get(item.skill.category) ?? [];
      bucket.push(item);
      map.set(item.skill.category, bucket);
    }
    return SKILL_CATEGORY_ORDER.filter((cat) => (map.get(cat)?.length ?? 0) > 0).map((cat) => ({
      category: cat,
      items: map.get(cat) ?? [],
    }));
  }, [skills.data]);

  const submitCreate = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = newName.trim();
    if (trimmed === "" || createSkill.isPending) {
      return;
    }
    try {
      setError(null);
      const created = await createSkill.mutateAsync({
        name: trimmed,
        category: newCategory,
      });
      setNewName("");
      setActiveId(created.id);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleSaveSkill = async () => {
    if (!activeId) {
      return;
    }
    try {
      setError(null);
      const aliases = editAliases
        .split(/[,，]/)
        .map((s) => s.trim())
        .filter((s) => s !== "");
      await updateSkill.mutateAsync({
        id: activeId,
        input: {
          name: editName,
          aliases,
          category: editCategory,
          proficiency: editProficiency,
          color: editColor,
        },
      });
      setSavedNotice(true);
      window.setTimeout(() => setSavedNotice(false), 1800);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleMerge = async () => {
    if (!activeId || mergeTargetId === "") {
      return;
    }
    try {
      setError(null);
      const merged = await mergeSkills.mutateAsync({
        sourceId: activeId,
        targetId: mergeTargetId,
      });
      setMergeOpen(false);
      setMergeTargetId("");
      setActiveId(merged.id);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleDelete = async () => {
    if (!activeId) {
      return;
    }
    try {
      await deleteSkill.mutateAsync(activeId);
      setConfirmDelete(false);
      setActiveId(null);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <div className="flex flex-1 flex-col gap-5 overflow-y-auto p-6">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-baseline gap-3">
          <h1 className="text-xl font-semibold tracking-tight">技术栈词典</h1>
          {skills.data !== undefined && (
            <span className="inline-flex items-baseline gap-1 text-xs text-muted-foreground tabular-nums">
              <SlidingNumber number={skills.data.length} initiallyStable />
              <span>项技术栈</span>
            </span>
          )}
        </div>
        <form onSubmit={submitCreate} className="flex items-center gap-2">
          <select
            className={SELECT_CLASS}
            value={newCategory}
            onChange={(e) => setNewCategory(e.target.value as SkillCategory)}
          >
            {SKILL_CATEGORY_ORDER.map((c) => (
              <option key={c} value={c}>
                {SKILL_CATEGORY_LABELS[c]}
              </option>
            ))}
          </select>
          <Input
            aria-label="新技术名称"
            data-quick-create
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            placeholder="新增技术栈…"
            className="h-8 w-44 text-xs"
          />
          <Button type="submit" size="sm" disabled={newName.trim() === "" || createSkill.isPending}>
            <Plus className="size-4" />
            添加
          </Button>
        </form>
      </header>

      {error !== null && activeId === null && <p className="text-xs text-destructive">{error}</p>}

      {skills.data?.length === 0 && (
        <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed p-10 text-muted-foreground">
          <Layers className="size-8" />
          <p className="text-sm">还没有技术栈条目。可在上方添加，或在项目工作台里直接回车创建并绑定。</p>
        </div>
      )}

      {grouped.map(({ category, items }) => (
        <section key={category} className="flex flex-col gap-2">
          <h2 className="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
            {SKILL_CATEGORY_LABELS[category]} ({items.length})
          </h2>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
            {items.map(({ skill, project_count, pitfall_count }) => (
              <button
                key={skill.id}
                type="button"
                onClick={() => setActiveId(skill.id)}
                onPointerMove={trackSpotlightPointer}
                className="atlas-spotlight flex flex-col gap-1.5 rounded-lg border bg-card p-3.5 text-left transition-colors duration-200"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="inline-flex items-center gap-1.5 truncate text-sm font-medium">
                    {skill.color && (
                      <span className="size-2 rounded-full" style={{ backgroundColor: skill.color }} />
                    )}
                    {skill.name}
                  </span>
                  <Badge variant="secondary" className="text-[10px]">
                    {SKILL_PROFICIENCY_LABELS[skill.proficiency]}
                  </Badge>
                </div>
                {skill.aliases.length > 0 && (
                  <p className="truncate text-[11px] text-muted-foreground">
                    别名：{skill.aliases.join(" / ")}
                  </p>
                )}
                <p className="mt-auto text-[11px] text-muted-foreground">
                  {project_count} 个项目 · {pitfall_count} 条踩坑
                </p>
              </button>
            ))}
          </div>
        </section>
      ))}

      <Sheet
        open={activeId !== null}
        onOpenChange={(open) => {
          if (!open) {
            setActiveId(null);
            if (searchParams.has("drawer")) {
              setSearchParams({}, { replace: true });
            }
          }
        }}
      >
        <SheetContent className="max-w-xl">
          {evidence.data && hydratedIdRef.current === evidence.data.skill.id && (
            <>
              <SheetHeader>
                <SheetTitle>{evidence.data.skill.name}</SheetTitle>
                <SheetDescription>编辑属性、管理别名、合并同义词或反查实战证据</SheetDescription>
              </SheetHeader>

              <div className="flex flex-1 flex-col gap-5 overflow-y-auto p-5">
                <div className="flex flex-col gap-3 rounded-lg border bg-card p-4">
                  <div className="grid grid-cols-2 gap-3">
                    <div className="flex flex-col gap-1">
                      <Label>名称</Label>
                      <Input value={editName} onChange={(e) => setEditName(e.target.value)} className="h-8 text-xs" />
                    </div>
                    <div className="flex flex-col gap-1">
                      <Label>标签色（可选，如 #3b82f6）</Label>
                      <Input
                        value={editColor}
                        onChange={(e) => setEditColor(e.target.value)}
                        placeholder="#3b82f6"
                        className="h-8 text-xs"
                      />
                    </div>
                    <div className="flex flex-col gap-1">
                      <Label>分类</Label>
                      <select
                        className={SELECT_CLASS}
                        value={editCategory}
                        onChange={(e) => setEditCategory(e.target.value as SkillCategory)}
                      >
                        {SKILL_CATEGORY_ORDER.map((c) => (
                          <option key={c} value={c}>
                            {SKILL_CATEGORY_LABELS[c]}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div className="flex flex-col gap-1">
                      <Label>熟练度</Label>
                      <select
                        className={SELECT_CLASS}
                        value={editProficiency}
                        onChange={(e) => setEditProficiency(e.target.value as SkillProficiency)}
                      >
                        {(Object.keys(SKILL_PROFICIENCY_LABELS) as SkillProficiency[]).map((p) => (
                          <option key={p} value={p}>
                            {SKILL_PROFICIENCY_LABELS[p]}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>
                  <div className="flex flex-col gap-1">
                    <Label>别名列表（逗号分隔，检索与新建时自动匹配）</Label>
                    <Input
                      value={editAliases}
                      onChange={(e) => setEditAliases(e.target.value)}
                      placeholder="例如：pg, postgres, psql"
                      className="h-8 text-xs"
                    />
                  </div>
                  <div className="flex items-center justify-between pt-1">
                    {error !== null ? (
                      <span className="text-xs text-destructive">{error}</span>
                    ) : savedNotice ? (
                      <span className="text-xs text-emerald-600 dark:text-emerald-400">已保存</span>
                    ) : (
                      <span />
                    )}
                    <Button size="sm" onClick={() => void handleSaveSkill()} disabled={updateSkill.isPending}>
                      保存变更
                    </Button>
                  </div>
                </div>

                <section className="flex flex-col gap-2">
                  <h3 className="text-xs font-semibold text-muted-foreground">
                    关联项目 ({evidence.data.projects.length})
                  </h3>
                  {evidence.data.projects.length === 0 ? (
                    <p className="text-xs text-muted-foreground">暂未绑定任何项目。</p>
                  ) : (
                    <ul className="divide-y rounded-lg border bg-card">
                      {evidence.data.projects.map((p) => (
                        <li key={p.id}>
                          <button
                            type="button"
                            onClick={() => navigate(`/projects/${p.id}`)}
                            className="flex w-full items-center justify-between px-3 py-2 text-left text-xs hover:bg-muted/40"
                          >
                            <span className="font-medium">{p.name}</span>
                            <span className="text-muted-foreground">{p.role_note || p.status}</span>
                          </button>
                        </li>
                      ))}
                    </ul>
                  )}
                </section>

                <section className="flex flex-col gap-2">
                  <h3 className="text-xs font-semibold text-muted-foreground">
                    关联踩坑证据 ({evidence.data.pitfalls.length})
                  </h3>
                  {evidence.data.pitfalls.length === 0 ? (
                    <p className="text-xs text-muted-foreground">暂无关联踩坑记录。</p>
                  ) : (
                    <ul className="divide-y rounded-lg border bg-card">
                      {evidence.data.pitfalls.map((f) => (
                        <li key={f.id}>
                          <button
                            type="button"
                            onClick={() =>
                              navigate(
                                f.project_id
                                  ? `/projects/${f.project_id}?tab=pitfalls&drawer=${f.id}`
                                  : `/pitfalls?drawer=${f.id}`,
                              )
                            }
                            className="flex w-full items-center justify-between px-3 py-2 text-left text-xs hover:bg-muted/40"
                          >
                            <span className="truncate font-medium">{f.title}</span>
                            <span className="shrink-0 text-muted-foreground">
                              {f.project_name ?? "独立"} · {PITFALL_STATUS_LABELS[f.status as keyof typeof PITFALL_STATUS_LABELS] ?? f.status}
                            </span>
                          </button>
                        </li>
                      ))}
                    </ul>
                  )}
                </section>

                <section className="flex flex-col gap-2">
                  <h3 className="text-xs font-semibold text-muted-foreground">
                    关联知识笔记 ({evidence.data.notes.length})
                  </h3>
                  {evidence.data.notes.length === 0 ? (
                    <p className="text-xs text-muted-foreground">暂无关联知识笔记。</p>
                  ) : (
                    <ul className="divide-y rounded-lg border bg-card">
                      {evidence.data.notes.map((n) => (
                        <li key={n.id}>
                          <button
                            type="button"
                            onClick={() => navigate(`/kb?note=${n.id}`)}
                            className="flex w-full items-center justify-between px-3 py-2 text-left text-xs hover:bg-muted/40"
                          >
                            <span className="truncate font-medium">{n.title}</span>
                            <span className="shrink-0 text-muted-foreground">{n.folder_path}</span>
                          </button>
                        </li>
                      ))}
                    </ul>
                  )}
                </section>
              </div>

              <div className="flex items-center justify-between border-t px-5 py-3">
                <Button variant="destructive" size="sm" onClick={() => setConfirmDelete(true)}>
                  <Trash2 className="size-3.5" />
                  删除
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => {
                    setMergeTargetId("");
                    setMergeOpen(true);
                  }}
                >
                  <Merge className="size-3.5" />
                  合并至其他技能
                </Button>
              </div>
            </>
          )}
        </SheetContent>
      </Sheet>

      <Dialog open={mergeOpen} onOpenChange={setMergeOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>事务化合并技能</DialogTitle>
            <DialogDescription>
              将当前技能的全部项目与踩坑关联迁入目标技能，并自动把旧名称与旧别名沉淀进目标技能的别名列表（防复发重复创建）。
            </DialogDescription>
          </DialogHeader>
          <select
            className={SELECT_CLASS}
            value={mergeTargetId}
            onChange={(e) => setMergeTargetId(e.target.value)}
          >
            <option value="">请选择合并目标技能…</option>
            {skills.data
              ?.filter((item) => item.skill.id !== activeId)
              .map((item) => (
                <option key={item.skill.id} value={item.skill.id}>
                  {item.skill.name}
                </option>
              ))}
          </select>
          <DialogFooter>
            <Button variant="outline" onClick={() => setMergeOpen(false)}>
              取消
            </Button>
            <Button
              disabled={mergeTargetId === "" || mergeSkills.isPending}
              onClick={() => void handleMerge()}
            >
              确认合并
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title="删除技术栈"
        description="将同步解除其在项目和踩坑上的关联关系，且无法恢复。"
        confirmLabel="删除"
        destructive
        pending={deleteSkill.isPending}
        onConfirm={handleDelete}
      />
    </div>
  );
}
