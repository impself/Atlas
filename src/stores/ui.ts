import { create } from "zustand";

interface UiState {
  sidebarCollapsed: boolean;
  toggleSidebar: () => void;
}

/**
 * 纯界面状态。按 AGENTS.md 4.3，这里禁止缓存来自后端的业务数据，
 * 那些数据一律交给 react-query。
 */
export const useUiStore = create<UiState>((set) => ({
  sidebarCollapsed: false,
  toggleSidebar: () => set((state) => ({ sidebarCollapsed: !state.sidebarCollapsed })),
}));
