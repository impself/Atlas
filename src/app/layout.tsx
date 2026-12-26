import { useEffect } from "react";
import { NavLink, Outlet } from "react-router-dom";
import { Bug, FolderKanban, Layers, PanelLeft, Settings } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import { useUiStore } from "@/stores/ui";
import { useCloseGuard } from "./close-guard";

/** 一级导航。 */
const NAV_ITEMS = [
  { to: "/projects", label: "项目档案", icon: FolderKanban },
  { to: "/pitfalls", label: "全局踩坑库", icon: Bug },
  { to: "/skills", label: "技术栈词典", icon: Layers },
] as const;

/**
 * 三段式工作台的左侧导航与主内容区：220px、可用 Ctrl/Cmd + \ 折叠。
 * 右侧抽屉在后续步骤由各功能页自行渲染。
 */
export function AppShell() {
  const collapsed = useUiStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useUiStore((state) => state.toggleSidebar);
  useCloseGuard();

  useEffect(() => {
    // Ctrl/Cmd + \ 折叠或展开侧边栏
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "\\" && (event.ctrlKey || event.metaKey)) {
        event.preventDefault();
        toggleSidebar();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [toggleSidebar]);

  const linkClass = ({ isActive }: { isActive: boolean }) =>
    cn(
      "flex items-center gap-3 rounded-md px-3 py-2 text-sm text-sidebar-foreground/80 hover:bg-sidebar-accent hover:text-sidebar-accent-foreground",
      isActive && "bg-sidebar-accent font-medium text-sidebar-accent-foreground",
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

        <nav className="flex flex-1 flex-col gap-1 p-2">
          {NAV_ITEMS.map(({ to, label, icon: Icon }) => (
            <NavLink key={to} to={to} title={label} className={linkClass}>
              <Icon className="size-4 shrink-0" />
              {!collapsed && <span className="truncate">{label}</span>}
            </NavLink>
          ))}
        </nav>

        <div className="border-t p-2">
          <NavLink to="/settings" title="数据备份与设置" className={linkClass}>
            <Settings className="size-4 shrink-0" />
            {!collapsed && <span className="truncate">数据备份与设置</span>}
          </NavLink>
        </div>
      </aside>

      <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <Outlet />
      </main>
    </div>
  );
}
