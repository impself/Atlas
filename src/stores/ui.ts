import { create } from "zustand";

export type ThemeMode = "light" | "dark" | "system";
export type NavGroupKey = "engineering" | "knowledge" | "career";

const THEME_STORAGE_KEY = "atlas.theme";
const NAV_GROUPS_STORAGE_KEY = "atlas.nav-groups";

const DEFAULT_COLLAPSED_GROUPS: Record<NavGroupKey, boolean> = {
  engineering: false,
  knowledge: false,
  career: false,
};

function loadInitialCollapsedGroups(): Record<NavGroupKey, boolean> {
  try {
    const raw = window.localStorage.getItem(NAV_GROUPS_STORAGE_KEY);
    if (raw) {
      const parsed: unknown = JSON.parse(raw);
      if (parsed && typeof parsed === "object") {
        const rec = parsed as Partial<Record<NavGroupKey, unknown>>;
        return {
          engineering: rec.engineering === true,
          knowledge: rec.knowledge === true,
          career: rec.career === true,
        };
      }
    }
  } catch {
    // 忽略不可访问或损坏的 localStorage
  }
  return { ...DEFAULT_COLLAPSED_GROUPS };
}

function loadInitialTheme(): ThemeMode {
  try {
    const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === "light" || saved === "dark" || saved === "system") {
      return saved;
    }
  } catch {
    // 忽略不可访问的 localStorage 环境
  }
  return "system";
}

export function applyTheme(mode: ThemeMode): void {
  const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
  const isDark = mode === "dark" || (mode === "system" && prefersDark);
  document.documentElement.classList.toggle("dark", isDark);
}

interface UiState {
  sidebarCollapsed: boolean;
  toggleSidebar: () => void;
  navGroupsCollapsed: Record<NavGroupKey, boolean>;
  toggleNavGroup: (group: NavGroupKey) => void;
  commandPaletteOpen: boolean;
  setCommandPaletteOpen: (open: boolean) => void;
  theme: ThemeMode;
  setTheme: (theme: ThemeMode) => void;
  toggleTheme: () => void;
}

/**
 * 纯界面状态。按 AGENTS.md 4.3，这里禁止缓存来自后端的业务数据，
 * 那些数据一律交给 react-query。
 */
export const useUiStore = create<UiState>((set, get) => ({
  sidebarCollapsed: false,
  toggleSidebar: () => set((state) => ({ sidebarCollapsed: !state.sidebarCollapsed })),
  navGroupsCollapsed: loadInitialCollapsedGroups(),
  toggleNavGroup: (group) => {
    const next = {
      ...get().navGroupsCollapsed,
      [group]: !get().navGroupsCollapsed[group],
    };
    try {
      window.localStorage.setItem(NAV_GROUPS_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // 忽略存储限制
    }
    set({ navGroupsCollapsed: next });
  },
  commandPaletteOpen: false,
  setCommandPaletteOpen: (open) => set({ commandPaletteOpen: open }),
  theme: loadInitialTheme(),
  setTheme: (theme) => {
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // 忽略存储限制
    }
    applyTheme(theme);
    set({ theme });
  },
  toggleTheme: () => {
    const current = get().theme;
    const isCurrentlyDark = document.documentElement.classList.contains("dark");
    const next: ThemeMode = current === "system" ? (isCurrentlyDark ? "light" : "dark") : current === "dark" ? "light" : "dark";
    get().setTheme(next);
  },
}));
