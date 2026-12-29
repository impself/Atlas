import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Command } from "cmdk";
import {
  BookOpen,
  BriefcaseBusiness,
  Bug,
  FolderKanban,
  GitBranch,
  HardDriveDownload,
  HelpCircle,
  Layers,
  Library,
  MessageSquareText,
  Moon,
  Plus,
  Search,
  Settings,
  Sparkles,
  Sun,
} from "lucide-react";
import { commands, type EntityType, type SearchHit } from "@/bindings";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { useCreatePitfall } from "@/features/pitfalls/api";
import { useCreateProject } from "@/features/projects/api";
import { useCreateManualBackup } from "@/features/settings/api";
import { callIpc, toIpcError } from "@/lib/ipc";
import { ENTITY_TYPE_LABELS } from "@/lib/labels";
import { useUiStore } from "@/stores/ui";

function EntityIcon({ type }: { type: EntityType }) {
  switch (type) {
    case "project":
      return <FolderKanban className="size-3.5 shrink-0 text-muted-foreground" />;
    case "pitfall":
      return <Bug className="size-3.5 shrink-0 text-muted-foreground" />;
    case "decision":
      return <GitBranch className="size-3.5 shrink-0 text-muted-foreground" />;
    case "harvest":
      return <Sparkles className="size-3.5 shrink-0 text-muted-foreground" />;
    case "interview_question":
      return <HelpCircle className="size-3.5 shrink-0 text-muted-foreground" />;
    case "note":
      return <BookOpen className="size-3.5 shrink-0 text-muted-foreground" />;
    case "prompt":
      return <MessageSquareText className="size-3.5 shrink-0 text-muted-foreground" />;
    case "skill":
      return <Layers className="size-3.5 shrink-0 text-muted-foreground" />;
    case "article":
      return <Library className="size-3.5 shrink-0 text-muted-foreground" />;
    case "topic":
      return <BookOpen className="size-3.5 shrink-0 text-muted-foreground" />;
    case "job_application":
      return <BriefcaseBusiness className="size-3.5 shrink-0 text-muted-foreground" />;
  }
}

/** `Cmd/Ctrl + K` 全局瞬搜与命令面板：基于后端 Token 级混合检索引擎与快捷动作。 */
export function CommandPalette() {
  const navigate = useNavigate();
  const open = useUiStore((s) => s.commandPaletteOpen);
  const setOpen = useUiStore((s) => s.setCommandPaletteOpen);
  const toggleTheme = useUiStore((s) => s.toggleTheme);

  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [backupError, setBackupError] = useState<string | null>(null);

  const createProject = useCreateProject();
  const createPitfall = useCreatePitfall();
  const createBackup = useCreateManualBackup();

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setOpen(!useUiStore.getState().commandPaletteOpen);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setOpen]);

  useEffect(() => {
    if (!open) {
      setQuery("");
      setHits([]);
      setError(null);
      setBackupError(null);
      return;
    }
    const trimmed = query.trim();
    if (trimmed === "") {
      setHits([]);
      setSearching(false);
      return;
    }
    let active = true;
    setSearching(true);
    setError(null);
    const timer = window.setTimeout(() => {
      void callIpc(() => commands.searchGlobal(trimmed, 40))
        .then((res) => {
          if (active) {
            setHits(res);
          }
        })
        .catch((err: unknown) => {
          if (active) {
            setError(toIpcError(err).message);
          }
        })
        .finally(() => {
          if (active) {
            setSearching(false);
          }
        });
    }, 100);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [open, query]);

  const jumpToHit = (hit: SearchHit) => {
    setOpen(false);
    switch (hit.entity_type) {
      case "project":
        navigate(`/projects/${hit.entity_id}`);
        break;
      case "pitfall":
        navigate(
          hit.project_id
            ? `/projects/${hit.project_id}?tab=pitfalls&drawer=${hit.entity_id}`
            : `/pitfalls?drawer=${hit.entity_id}`,
        );
        break;
      case "decision":
        if (hit.project_id) {
          navigate(`/projects/${hit.project_id}?tab=decisions&drawer=${hit.entity_id}`);
        } else {
          setError("该决策缺少所属项目信息，无法跳转。");
          setOpen(true);
        }
        break;
      case "harvest":
        if (hit.project_id) {
          navigate(`/projects/${hit.project_id}?tab=harvests&drawer=${hit.entity_id}`);
        } else {
          setError("该亮点缺少所属项目信息，无法跳转。");
          setOpen(true);
        }
        break;
      case "interview_question":
        if (hit.project_id) {
          navigate(`/projects/${hit.project_id}?tab=interview&drawer=${hit.entity_id}`);
        } else {
          setError("该面试题缺少所属项目信息，无法跳转。");
          setOpen(true);
        }
        break;
      case "note":
        navigate(`/kb?note=${hit.entity_id}`);
        break;
      case "prompt":
        navigate(`/prompts?prompt=${hit.entity_id}`);
        break;
      case "skill":
        navigate(`/skills?drawer=${hit.entity_id}`);
        break;
      case "article":
        navigate(`/reading/${hit.entity_id}`);
        break;
      case "topic":
        navigate(`/topics/${hit.entity_id}`);
        break;
      case "job_application":
        navigate(`/career?app=${hit.entity_id}`);
        break;
    }
  };

  const quickCreateProject = async () => {
    if (createProject.isPending) {
      return;
    }
    const name = query.trim() || "未命名项目";
    try {
      setError(null);
      const created = await createProject.mutateAsync({ name });
      setOpen(false);
      navigate(`/projects/${created.id}`);
    } catch (err: unknown) {
      setError(`新建项目失败：${toIpcError(err).message}`);
    }
  };

  const quickCreatePitfall = async () => {
    if (createPitfall.isPending) {
      return;
    }
    const title = query.trim() || "待补充排错记录";
    try {
      setError(null);
      const created = await createPitfall.mutateAsync({ title });
      setOpen(false);
      navigate(`/pitfalls?drawer=${created.id}`);
    } catch (err: unknown) {
      setError(`新建踩坑失败：${toIpcError(err).message}`);
    }
  };

  const resultTypes = Array.from(new Set(hits.map((hit) => hit.entity_type)));
  const grouped = resultTypes.map((type) => ({
    type,
    items: hits.filter((h) => h.entity_type === type),
  }));

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogContent className="max-w-xl gap-0 overflow-hidden p-0" showClose={false}>
        <DialogTitle className="sr-only">全局搜索与命令面板</DialogTitle>
        <Command shouldFilter={false} className="flex flex-col bg-popover text-popover-foreground">
          <div className="flex items-center gap-2 border-b px-3">
            <Search className="size-4 shrink-0 text-muted-foreground" />
            <Command.Input
              autoFocus
              value={query}
              onValueChange={setQuery}
              placeholder="搜索项目、踩坑、决策、亮点、面试题、笔记（支持短词/别名）或执行命令…"
              className="h-11 w-full bg-transparent text-sm outline-none placeholder:text-muted-foreground"
            />
          </div>

          <Command.List className="max-h-96 overflow-y-auto p-1.5">
            {backupError !== null && (
              <div className="px-3 py-2 text-xs text-destructive">创建快照失败：{backupError}</div>
            )}
            {error !== null && (
              <div className="px-3 py-2 text-xs text-destructive">检索失败：{error}</div>
            )}
            {searching && (
              <div className="px-3 py-2 text-xs text-muted-foreground">检索中…</div>
            )}
            {!searching && query.trim() !== "" && hits.length === 0 && error === null && (
              <Command.Empty className="px-3 py-6 text-center text-xs text-muted-foreground">
                未找到匹配 “{query.trim()}” 的记录。
              </Command.Empty>
            )}

            {grouped.map(({ type, items }) => (
              <Command.Group
                key={type}
                heading={ENTITY_TYPE_LABELS[type]}
                className="[&_[cmdk-group-heading]]:px-2 [&_[cmdk-group-heading]]:py-1.5 [&_[cmdk-group-heading]]:text-[11px] [&_[cmdk-group-heading]]:font-medium [&_[cmdk-group-heading]]:text-muted-foreground"
              >
                {items.map((hit) => (
                  <Command.Item
                    key={`${hit.entity_type}:${hit.entity_id}`}
                    value={`${hit.entity_type}:${hit.entity_id}`}
                    onSelect={() => jumpToHit(hit)}
                    className="flex cursor-pointer flex-col gap-0.5 rounded-md px-2.5 py-2 text-sm aria-selected:bg-accent"
                  >
                    <div className="flex items-center gap-2">
                      <EntityIcon type={hit.entity_type} />
                      <span className="truncate font-medium">
                        {highlightTokens(hit.title, query)}
                      </span>
                      {hit.project_name && hit.entity_type !== "project" && (
                        <span className="ml-auto shrink-0 text-[11px] text-muted-foreground">
                          {hit.project_name}
                        </span>
                      )}
                    </div>
                    {hit.snippet !== "" && (
                      <p className="truncate pl-5 text-xs text-muted-foreground">
                        {highlightTokens(hit.snippet, query)}
                      </p>
                    )}
                  </Command.Item>
                ))}
              </Command.Group>
            ))}

            <Command.Group
              heading="快捷动作"
              className="border-t pt-1 [&_[cmdk-group-heading]]:px-2 [&_[cmdk-group-heading]]:py-1.5 [&_[cmdk-group-heading]]:text-[11px] [&_[cmdk-group-heading]]:font-medium [&_[cmdk-group-heading]]:text-muted-foreground"
            >
              <Command.Item
                onSelect={() => void quickCreateProject()}
                className="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-xs aria-selected:bg-accent"
              >
                <Plus className="size-3.5 text-muted-foreground" />
                新建项目{query.trim() !== "" ? `：“${query.trim()}”` : ""}
              </Command.Item>
              <Command.Item
                onSelect={() => void quickCreatePitfall()}
                className="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-xs aria-selected:bg-accent"
              >
                <Bug className="size-3.5 text-muted-foreground" />
                极速记一条踩坑{query.trim() !== "" ? `：“${query.trim()}”` : ""}
              </Command.Item>
              <Command.Item
                disabled={createBackup.isPending}
                onSelect={() => {
                  setBackupError(null);
                  createBackup.mutate(undefined, {
                    onSuccess: () => setOpen(false),
                    onError: (err) => setBackupError(toIpcError(err).message),
                  });
                }}
                className="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-xs aria-selected:bg-accent"
              >
                <HardDriveDownload className="size-3.5 text-muted-foreground" />
                {createBackup.isPending ? "正在保存并创建快照…" : "立即创建快照备份"}
              </Command.Item>
              <Command.Item
                onSelect={() => {
                  toggleTheme();
                  setOpen(false);
                }}
                className="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-xs aria-selected:bg-accent"
              >
                <Sun className="hidden size-3.5 text-muted-foreground dark:block" />
                <Moon className="block size-3.5 text-muted-foreground dark:hidden" />
                切换明暗主题
              </Command.Item>
              <Command.Item
                onSelect={() => {
                  setOpen(false);
                  navigate("/settings");
                }}
                className="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-xs aria-selected:bg-accent"
              >
                <Settings className="size-3.5 text-muted-foreground" />
                前往数据备份与设置
              </Command.Item>
            </Command.Group>
          </Command.List>
        </Command>
      </DialogContent>
    </Dialog>
  );
}

function escapeRegExp(str: string): string {
  return str.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function highlightTokens(text: string, query: string): React.ReactNode {
  const tokens = query
    .trim()
    .split(/\s+/)
    .filter((t) => t.length > 0)
    .map(escapeRegExp);
  if (tokens.length === 0) {
    return text;
  }
  const regex = new RegExp(`(${tokens.join("|")})`, "ig");
  const parts = text.split(regex);
  return parts.map((part, idx) =>
    idx % 2 === 1 ? (
      <mark key={idx} className="rounded bg-amber-300/40 px-0.5 text-foreground dark:bg-amber-400/25">
        {part}
      </mark>
    ) : (
      <span key={idx}>{part}</span>
    ),
  );
}
