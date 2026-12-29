import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { motion } from "motion/react";
import { matchPath, NavLink, Outlet, useLocation, useNavigate } from "react-router-dom";
import {
  AlertCircle,
  BookOpen,
  BookSearch,
  BriefcaseBusiness,
  Bug,
  ChevronDown,
  ChevronRight,
  FolderKanban,
  FolderOpen,
  Layers,
  Library,
  MessageSquareText,
  NotebookPen,
  PanelLeft,
  Pin,
  Search,
  Settings,
  UserRound,
} from "lucide-react";
import type { Project } from "@/bindings";
import { CommandPalette } from "@/components/command-palette/command-palette";
import { TaskDrawer } from "@/components/tasks/task-drawer";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { useProjects } from "@/features/projects/api";
import { loadProjectHub } from "@/features/projects/load-project-hub";
import { cn } from "@/lib/utils";
import { flushAllDirty, useDirtyStore } from "@/stores/dirty";
import { applyTheme, useUiStore, type NavGroupKey } from "@/stores/ui";
import { useCloseGuard } from "./close-guard";

interface NavItem {
  to: string;
  label: string;
  icon: typeof FolderKanban;
  exact?: boolean;
}

const NAV_GROUPS: { key: NavGroupKey; label: string; items: readonly NavItem[] }[] = [
  {
    key: "engineering",
    label: "工程与项目",
    items: [
      { to: "/projects", label: "项目档案", icon: FolderKanban },
      { to: "/pitfalls", label: "全局踩坑库", icon: Bug },
      { to: "/skills", label: "技术栈词典", icon: Layers },
    ],
  },
  {
    key: "knowledge",
    label: "阅读与知识",
    items: [
      { to: "/kb", label: "知识库", icon: BookOpen },
      { to: "/reading", label: "阅读馆", icon: Library },
      { to: "/reading-notes", label: "阅读笔记", icon: NotebookPen },
      { to: "/topics", label: "学习专题", icon: FolderOpen },
      { to: "/research", label: "资料研究", icon: BookSearch },
      { to: "/profile", label: "个人画像", icon: UserRound },
      { to: "/prompts", label: "提示词管理", icon: MessageSquareText },
    ],
  },
  {
    key: "career",
    label: "求职与投递",
    items: [{ to: "/career", label: "求职投递", icon: BriefcaseBusiness }],
  },
];

/** 快捷键提示按平台显示：macOS 用 ⌘，其余系统用 Ctrl。 */
const MOD = navigator.userAgent.includes("Mac") ? "⌘" : "Ctrl";
const SHORTCUT_SEARCH = `${MOD} K`;
const SHORTCUT_SIDEBAR = `${MOD} \\`;

/**
 * 侧栏提示：文字加快捷键，从右侧弹出，不挡住当前项。
 * 触发器必须是 className 为字符串的单个元素：asChild 会把 className 合并成字符串，函数式 className 会被破坏。
 */
function SideTooltip({
  label,
  shortcut,
  children,
}: {
  label: string;
  shortcut?: string;
  children: ReactNode;
}) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent side="right" sideOffset={8}>
        {label}
        {shortcut && <kbd className="ml-1.5 opacity-70">{shortcut}</kbd>}
      </TooltipContent>
    </Tooltip>
  );
}

/** 侧栏项目入口：名称被截断时才提示完整名称，看得全就不打扰。 */
function QuickProjectLink({ project }: { project: Project }) {
  const [truncated, setTruncated] = useState(false);
  const nameRef = useRef<HTMLSpanElement>(null);
  const location = useLocation();
  const to = `/projects/${project.id}`;

  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <NavLink
          to={to}
          className={cn(
            "flex items-center gap-2 rounded-md px-2.5 py-1 text-xs text-sidebar-foreground/75 hover:bg-sidebar-accent hover:text-sidebar-accent-foreground",
            location.pathname === to && "bg-sidebar-accent font-medium text-sidebar-accent-foreground",
          )}
          onPointerEnter={() => {
            const name = nameRef.current;
            setTruncated(name !== null && name.scrollWidth > name.clientWidth);
          }}
          onPointerMove={loadProjectHub}
          onFocus={loadProjectHub}
          onPointerDown={loadProjectHub}
        >
          {project.pinned ? (
            <Pin className="size-3 shrink-0 text-amber-500" />
          ) : (
            <span className="size-1.5 shrink-0 rounded-full bg-emerald-500" />
          )}
          <span ref={nameRef} className="truncate">
            {project.name}
          </span>
        </NavLink>
      </TooltipTrigger>
      {truncated && (
        <TooltipContent side="right" sideOffset={8}>
          {project.name}
        </TooltipContent>
      )}
    </Tooltip>
  );
}

/**
 * 三段式工作台的左侧导航与主内容区：220px、可用 Cmd/Ctrl + \ 折叠。
 * 顶部提供 Cmd/Ctrl + K 搜索触发，中部提供置顶/进行中项目快捷直达。
 */
export function AppShell() {
  const navigate = useNavigate();
  const location = useLocation();
  const collapsed = useUiStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useUiStore((state) => state.toggleSidebar);
  const navGroupsCollapsed = useUiStore((state) => state.navGroupsCollapsed);
  const toggleNavGroup = useUiStore((state) => state.toggleNavGroup);
  const setCommandPaletteOpen = useUiStore((state) => state.setCommandPaletteOpen);
  const theme = useUiStore((state) => state.theme);
  const projects = useProjects();
  const dirtyErrors = useDirtyStore((state) => state.errors);
  const dirtyErrorEntries = Object.entries(dirtyErrors);

  useCloseGuard();

  useEffect(() => {
    if (theme !== "system") {
      return;
    }
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = () => applyTheme("system");
    media.addEventListener("change", listener);
    return () => media.removeEventListener("change", listener);
  }, [theme]);

  const quickProjects = useMemo(
    () =>
      (projects.data ?? [])
        .filter((p) => p.pinned || p.status === "active")
        .slice(0, 8),
    [projects.data],
  );

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "\\" && (event.ctrlKey || event.metaKey)) {
        event.preventDefault();
        toggleSidebar();
      } else if (event.key.toLowerCase() === "n" && (event.ctrlKey || event.metaKey)) {
        event.preventDefault();
        if (document.querySelector('[role="dialog"][data-state="open"]')) {
          return;
        }
        const target = document.querySelector<HTMLElement>("main [data-quick-create]");
        if (target instanceof HTMLButtonElement) {
          target.click();
        } else if (target) {
          target.focus();
        } else if (
          matchPath("/projects/:projectId", location.pathname) &&
          (new URLSearchParams(location.search).get("tab") ?? "overview") === "overview"
        ) {
          navigate("?tab=pitfalls", { state: { focusQuickCreate: true } });
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [location.pathname, location.search, navigate, toggleSidebar]);

  const linkClass = (isActive: boolean) =>
    cn(
      "relative flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm text-sidebar-foreground/78 transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground",
      isActive && "font-medium text-sidebar-accent-foreground",
      collapsed && "justify-center px-0",
    );

  /** 导航高亮判断：标明 exact 时仅精确匹配，避免 `/career` 与 `/career/resumes` 同时高亮。 */
  const isActivePath = (to: string, exact = false) =>
    exact
      ? location.pathname === to
      : location.pathname === to || location.pathname.startsWith(`${to}/`);

  const searchButton = (
    <Button
      type="button"
      variant="outline"
      size={collapsed ? "icon-sm" : "sm"}
      onClick={() => setCommandPaletteOpen(true)}
      aria-label="搜索"
      className={cn("w-full justify-start text-xs text-muted-foreground", collapsed && "justify-center px-0")}
    >
      <Search className="size-3.5 shrink-0" />
      {!collapsed && (
        <>
          <span className="flex-1 text-left">搜索</span>
          <kbd className="rounded bg-muted px-1 py-0.5 text-[10px]">{SHORTCUT_SEARCH}</kbd>
        </>
      )}
    </Button>
  );

  return (
    <div className="flex h-screen overflow-hidden">
      <aside
        className={cn(
          "flex shrink-0 flex-col border-r bg-sidebar transition-[width] duration-200",
          collapsed ? "w-12" : "w-[220px]",
        )}
      >
        <div className={cn("flex h-12 items-center border-b", collapsed ? "justify-center" : "px-3")}>
          {!collapsed && <span className="flex-1 text-sm font-semibold tracking-tight">Atlas</span>}
          <SideTooltip
            label={collapsed ? "展开侧边栏" : "折叠侧边栏"}
            shortcut={SHORTCUT_SIDEBAR}
          >
            <Button
              variant="ghost"
              size="icon"
              onClick={toggleSidebar}
              aria-label={collapsed ? "展开侧边栏" : "折叠侧边栏"}
            >
              <PanelLeft className="size-4" />
            </Button>
          </SideTooltip>
        </div>

        <div className="p-2 pb-1">
          {collapsed ? (
            <SideTooltip label="搜索" shortcut={SHORTCUT_SEARCH}>
              {searchButton}
            </SideTooltip>
          ) : (
            searchButton
          )}
        </div>

        <nav className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto px-2 py-1.5">
          {NAV_GROUPS.map((group) => {
            const groupCollapsed = !collapsed && navGroupsCollapsed[group.key];
            return (
              <div key={group.key} className="flex flex-col gap-0.5">
                {!collapsed ? (
                  <button
                    type="button"
                    onClick={() => toggleNavGroup(group.key)}
                    className="flex items-center gap-1 rounded px-1.5 py-1 text-left text-[11px] font-medium text-muted-foreground transition-colors hover:text-foreground"
                  >
                    {groupCollapsed ? (
                      <ChevronRight className="size-3 shrink-0" />
                    ) : (
                      <ChevronDown className="size-3 shrink-0" />
                    )}
                    <span className="truncate">{group.label}</span>
                  </button>
                ) : (
                  <div className="my-1 border-t border-sidebar-border/70 first:hidden" />
                )}
                {!groupCollapsed &&
                  group.items.map(({ to, label, icon: Icon, exact }) => {
                    const isActive = isActivePath(to, exact);
                    const link = (
                      <NavLink key={to} to={to} className={linkClass(isActive)}>
                        {isActive && (
                          <motion.span
                            layoutId="atlas-nav-active-pill"
                            transition={{ type: "spring", stiffness: 460, damping: 36 }}
                            className="pointer-events-none absolute inset-0 rounded-md bg-sidebar-accent shadow-xs"
                          />
                        )}
                        <Icon className="relative z-10 size-4 shrink-0" />
                        {!collapsed && <span className="relative z-10 truncate">{label}</span>}
                      </NavLink>
                    );
                    return collapsed ? (
                      <SideTooltip key={to} label={label}>
                        {link}
                      </SideTooltip>
                    ) : (
                      link
                    );
                  })}
                {!collapsed &&
                  !groupCollapsed &&
                  group.key === "engineering" &&
                  quickProjects.length > 0 && (
                    <div className="mt-1 flex flex-col gap-0.5 border-l border-sidebar-border/70 pl-2">
                      {quickProjects.map((project) => (
                        <QuickProjectLink key={project.id} project={project} />
                      ))}
                    </div>
                  )}
              </div>
            );
          })}
        </nav>

        <div className="border-t p-2">
          {collapsed ? (
            <SideTooltip label="设置">
              <NavLink to="/settings" className={linkClass(isActivePath("/settings"))}>
                <Settings className="size-4 shrink-0" />
              </NavLink>
            </SideTooltip>
          ) : (
            <NavLink to="/settings" className={linkClass(isActivePath("/settings"))}>
              <Settings className="size-4 shrink-0" />
              <span className="truncate">设置</span>
            </NavLink>
          )}
        </div>
      </aside>

      <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {dirtyErrorEntries.length > 0 && (
          <div className="flex items-center gap-2 border-b border-destructive/30 bg-destructive/10 px-4 py-1.5 text-xs text-destructive">
            <AlertCircle className="size-3.5 shrink-0" />
            <Tooltip>
              <TooltipTrigger asChild>
                <span className="min-w-0 flex-1 truncate">
                  有 {dirtyErrorEntries.length} 处修改没有保存成功
                </span>
              </TooltipTrigger>
              <TooltipContent side="bottom" align="start" className="max-w-80">
                {dirtyErrorEntries.map(([, msg]) => msg).join("；")}
              </TooltipContent>
            </Tooltip>
            <Button
              type="button"
              size="sm"
              variant="outline"
              className="h-6 border-destructive/40 px-2 text-xs text-destructive hover:bg-destructive/10"
              onClick={() => void flushAllDirty()}
            >
              重试保存
            </Button>
          </div>
        )}
        <Outlet />
      </main>

      <CommandPalette />
      <TaskDrawer />
    </div>
  );
}
