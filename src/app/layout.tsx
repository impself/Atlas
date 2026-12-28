import { useEffect, useMemo } from "react";
import { motion } from "motion/react";
import { matchPath, NavLink, Outlet, useLocation, useNavigate } from "react-router-dom";
import {
  AlertCircle,
  BookOpen,
  Bug,
  FolderKanban,
  Layers,
  MessageSquareText,
  PanelLeft,
  Pin,
  Search,
  Settings,
} from "lucide-react";
import { CommandPalette } from "@/components/command-palette/command-palette";
import { Button } from "@/components/ui/button";
import { useProjects } from "@/features/projects/api";
import { cn } from "@/lib/utils";
import { flushAllDirty, useDirtyStore } from "@/stores/dirty";
import { applyTheme, useUiStore } from "@/stores/ui";
import { useCloseGuard } from "./close-guard";

/** 一级导航。 */
const NAV_ITEMS = [
  { to: "/projects", label: "项目档案", icon: FolderKanban },
  { to: "/kb", label: "知识库", icon: BookOpen },
  { to: "/prompts", label: "提示词管理", icon: MessageSquareText },
  { to: "/pitfalls", label: "全局踩坑库", icon: Bug },
  { to: "/skills", label: "技术栈词典", icon: Layers },
] as const;

/**
 * 三段式工作台的左侧导航与主内容区：220px、可用 Cmd/Ctrl + \ 折叠。
 * 顶部提供 Cmd/Ctrl + K 搜索触发，中部提供置顶/进行中项目快捷直达。
 */
export function AppShell() {
  const navigate = useNavigate();
  const location = useLocation();
  const collapsed = useUiStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useUiStore((state) => state.toggleSidebar);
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

  const linkClass = ({ isActive }: { isActive: boolean }) =>
    cn(
      "relative flex items-center gap-2.5 rounded-md px-2.5 py-1.5 text-sm text-sidebar-foreground/78 transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground",
      isActive && "font-medium text-sidebar-accent-foreground",
      collapsed && "justify-center px-0",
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
          <Button
            variant="ghost"
            size="icon"
            onClick={toggleSidebar}
            aria-label={collapsed ? "展开侧边栏" : "折叠侧边栏"}
            title="折叠 / 展开（Cmd/Ctrl + \）"
          >
            <PanelLeft className="size-4" />
          </Button>
        </div>

        <div className="p-2 pb-1">
          <Button
            type="button"
            variant="outline"
            size={collapsed ? "icon-sm" : "sm"}
            onClick={() => setCommandPaletteOpen(true)}
            title="全局搜索与命令（Cmd/Ctrl + K）"
            className={cn("w-full justify-start text-xs text-muted-foreground", collapsed && "justify-center px-0")}
          >
            <Search className="size-3.5 shrink-0" />
            {!collapsed && (
              <>
                <span className="flex-1 text-left">搜索 / 命令…</span>
                <kbd className="rounded bg-muted px-1 py-0.5 text-[10px]">⌘K</kbd>
              </>
            )}
          </Button>
        </div>

        <nav className="flex flex-col gap-0.5 px-2 py-1">
          {NAV_ITEMS.map(({ to, label, icon: Icon }) => (
            <NavLink key={to} to={to} title={label} className={linkClass}>
              {({ isActive }) => (
                <>
                  {isActive && (
                    <motion.span
                      layoutId="atlas-nav-active-pill"
                      transition={{ type: "spring", stiffness: 460, damping: 36 }}
                      className="pointer-events-none absolute inset-0 rounded-md bg-sidebar-accent shadow-xs"
                    />
                  )}
                  <Icon className="relative z-10 size-4 shrink-0" />
                  {!collapsed && <span className="relative z-10 truncate">{label}</span>}
                </>
              )}
            </NavLink>
          ))}
        </nav>

        {!collapsed && quickProjects.length > 0 && (
          <div className="mt-2 flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto border-t px-2 pt-3">
            <span className="px-2 text-[11px] font-medium text-muted-foreground">置顶 / 进行中</span>
            {quickProjects.map((project) => (
              <NavLink
                key={project.id}
                to={`/projects/${project.id}`}
                title={project.name}
                className={({ isActive }) =>
                  cn(
                    "flex items-center gap-2 rounded-md px-2.5 py-1 text-xs text-sidebar-foreground/75 hover:bg-sidebar-accent hover:text-sidebar-accent-foreground",
                    isActive && "bg-sidebar-accent font-medium text-sidebar-accent-foreground",
                  )
                }
              >
                {project.pinned ? (
                  <Pin className="size-3 shrink-0 text-amber-500" />
                ) : (
                  <span className="size-1.5 shrink-0 rounded-full bg-emerald-500" />
                )}
                <span className="truncate">{project.name}</span>
              </NavLink>
            ))}
          </div>
        )}
        {(collapsed || quickProjects.length === 0) && <div className="flex-1" />}

        <div className="border-t p-2">
          <NavLink to="/settings" title="数据备份与设置" className={linkClass}>
            <Settings className="size-4 shrink-0" />
            {!collapsed && <span className="truncate">数据备份与设置</span>}
          </NavLink>
        </div>
      </aside>

      <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {dirtyErrorEntries.length > 0 && (
          <div className="flex items-center gap-2 border-b border-destructive/30 bg-destructive/10 px-4 py-1.5 text-xs text-destructive">
            <AlertCircle className="size-3.5 shrink-0" />
            <span className="min-w-0 flex-1 truncate">
              有 {dirtyErrorEntries.length} 处修改保存失败：
              {dirtyErrorEntries.map(([id, msg]) => `${id}（${msg}）`).join("；")}
            </span>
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
    </div>
  );
}
