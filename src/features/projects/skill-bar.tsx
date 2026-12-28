import { useMemo, useState, type FormEvent } from "react";
import { Plus, X } from "lucide-react";
import type { ProjectSkillBadge } from "@/bindings";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  useBindSkillToProject,
  useCreateAndBindSkill,
  useSkills,
  useUnbindSkillFromProject,
  useUpdateProjectSkillNote,
} from "@/features/skills/api";
import { toIpcError } from "@/lib/ipc";

interface SkillBarProps {
  projectId: string;
  boundSkills: ProjectSkillBadge[];
}

/** 项目工作台顶部技术栈绑定条：支持名称/别名模糊匹配、回车即建即绑与角色备注内联编辑。 */
export function SkillBar({ projectId, boundSkills }: SkillBarProps) {
  const [adding, setAdding] = useState(false);
  const [query, setQuery] = useState("");
  const [editingSkillId, setEditingSkillId] = useState<string | null>(null);
  const [editingNote, setEditingNote] = useState("");
  const [error, setError] = useState<string | null>(null);

  const allSkills = useSkills();
  const bindSkill = useBindSkillToProject();
  const createAndBind = useCreateAndBindSkill();
  const unbindSkill = useUnbindSkillFromProject();
  const updateNote = useUpdateProjectSkillNote();

  const boundIds = useMemo(() => new Set(boundSkills.map((b) => b.skill_id)), [boundSkills]);

  const suggestions = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = allSkills.data ?? [];
    return list
      .filter((item) => !boundIds.has(item.skill.id))
      .filter((item) => {
        if (q === "") {
          return true;
        }
        return (
          item.skill.name.toLowerCase().includes(q) ||
          item.skill.aliases.some((a) => a.toLowerCase().includes(q))
        );
      })
      .slice(0, 8);
  }, [allSkills.data, boundIds, query]);

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = query.trim();
    if (trimmed === "") {
      return;
    }
    try {
      setError(null);
      await createAndBind.mutateAsync({ projectId, name: trimmed, roleNote: "" });
      setQuery("");
      setAdding(false);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const commitNote = async (skillId: string) => {
    try {
      setError(null);
      await updateNote.mutateAsync({ projectId, skillId, roleNote: editingNote });
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    } finally {
      setEditingSkillId(null);
    }
  };

  return (
    <div className="flex flex-wrap items-center gap-1.5">
      <span className="mr-1 text-xs text-muted-foreground">技术栈</span>
      {boundSkills.map((badge) => (
        <div
          key={badge.skill_id}
          className="inline-flex items-center gap-1 rounded-full border bg-muted/40 py-0.5 pr-1 pl-2.5 text-xs"
        >
          {badge.color && (
            <span className="size-1.5 rounded-full" style={{ backgroundColor: badge.color }} />
          )}
          <span className="font-medium">{badge.name}</span>
          {editingSkillId === badge.skill_id ? (
            <input
              autoFocus
              value={editingNote}
              onChange={(e) => setEditingNote(e.target.value)}
              onBlur={() => void commitNote(badge.skill_id)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  void commitNote(badge.skill_id);
                } else if (e.key === "Escape") {
                  setEditingSkillId(null);
                }
              }}
              placeholder="角色备注"
              className="w-24 rounded border bg-background px-1 text-[11px] outline-none"
            />
          ) : (
            <button
              type="button"
              onClick={() => {
                setEditingSkillId(badge.skill_id);
                setEditingNote(badge.role_note);
              }}
              className="text-[11px] text-muted-foreground hover:text-foreground"
              title="点击编辑角色备注"
            >
              {badge.role_note !== "" ? `· ${badge.role_note}` : "· +备注"}
            </button>
          )}
          <button
            type="button"
            aria-label={`移除 ${badge.name}`}
            className="rounded-full p-0.5 text-muted-foreground hover:bg-muted hover:text-foreground"
            onClick={() =>
              unbindSkill.mutate(
                { projectId, skillId: badge.skill_id },
                { onError: (err) => setError(toIpcError(err).message) },
              )
            }
          >
            <X className="size-3" />
          </button>
        </div>
      ))}

      {adding ? (
        <div className="relative">
          <form onSubmit={handleSubmit} className="flex items-center gap-1">
            <Input
              autoFocus
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") {
                  setAdding(false);
                  setQuery("");
                }
              }}
              placeholder="搜索或回车新建…"
              className="h-7 w-40 text-xs"
            />
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              aria-label="取消添加"
              onClick={() => {
                setAdding(false);
                setQuery("");
              }}
            >
              <X className="size-3" />
            </Button>
          </form>
          {(suggestions.length > 0 || query.trim() !== "") && (
            <div className="absolute top-8 left-0 z-30 w-56 rounded-lg border bg-popover p-1 shadow-md">
              {suggestions.map((item) => (
                <button
                  key={item.skill.id}
                  type="button"
                  onClick={() => {
                    void bindSkill
                      .mutateAsync({ projectId, skillId: item.skill.id, roleNote: "" })
                      .then(() => {
                        setQuery("");
                        setAdding(false);
                      })
                      .catch((err: unknown) => setError(toIpcError(err).message));
                  }}
                  className="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-left text-xs hover:bg-accent"
                >
                  <span className="font-medium">{item.skill.name}</span>
                  {item.skill.aliases.length > 0 && (
                    <span className="truncate text-[10px] text-muted-foreground">
                      {item.skill.aliases.join(", ")}
                    </span>
                  )}
                </button>
              ))}
              {query.trim() !== "" && (
                <button
                  type="button"
                  onClick={(e) => void handleSubmit(e)}
                  className="flex w-full items-center gap-1 rounded-md border-t px-2 py-1.5 text-left text-xs text-primary hover:bg-accent"
                >
                  <Plus className="size-3" />
                  创建并绑定 “{query.trim()}”
                </button>
              )}
            </div>
          )}
        </div>
      ) : (
        <Button
          type="button"
          variant="outline"
          size="xs"
          onClick={() => setAdding(true)}
          className="h-6 rounded-full px-2"
        >
          <Plus className="size-3" />
          绑定
        </Button>
      )}

      {error !== null && <span className="text-xs text-destructive">{error}</span>}
    </div>
  );
}
