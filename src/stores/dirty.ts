import { create } from "zustand";

/** 把某个实体的未落盘修改写出去的函数。 */
export type Flush = () => Promise<void>;

export interface DirtyEntry {
  flush: Flush;
  projectIds: readonly (string | null)[];
}

export interface FlushFailure {
  id: string;
  error: unknown;
}

interface DirtyState {
  /**
   * 尚未落盘的编辑：键是实体 id，值是把它写出去的函数。
   * 只登记如何保存及受影响的项目，不存放正文。
   */
  pending: Record<string, DirtyEntry>;
  /** 最近一次自动保存失败的错误信息（键同 pending），跨记录切换时仍可感知与重试。 */
  errors: Record<string, string>;
  /** 登记或更新一个实体的 flush。编辑器每次产生未保存修改时调用。 */
  register: (id: string, entry: DirtyEntry) => void;
  /** 只取消已保存的登记，保留同一实体更新的登记。 */
  clear: (id: string, flush: Flush) => void;
  /** 记录或清除某个实体的最近保存错误。 */
  setError: (id: string, message: string | null) => void;
  /** 丢弃指定实体的未落盘登记与错误（如记录已删除或用户确认放弃）。 */
  discard: (id: string) => void;
  /** 丢弃某项目及其子实体的全部未落盘登记与错误（删除项目时联动清理）。 */
  discardProject: (projectId: string) => void;
  /** 清空全部未落盘登记与错误（恢复快照 / 导入归档前放弃草稿时使用）。 */
  discardAll: () => void;
}

export const useDirtyStore = create<DirtyState>((set) => ({
  pending: {},
  errors: {},
  register: (id, entry) =>
    set((state) => {
      const nextErrors = { ...state.errors };
      delete nextErrors[id];
      return { pending: { ...state.pending, [id]: entry }, errors: nextErrors };
    }),
  clear: (id, flush) =>
    set((state) => {
      if (state.pending[id]?.flush !== flush) {
        return state;
      }
      const pending = { ...state.pending };
      const errors = { ...state.errors };
      delete pending[id];
      delete errors[id];
      return { pending, errors };
    }),
  setError: (id, message) =>
    set((state) => {
      if (message === null) {
        if (!(id in state.errors)) {
          return state;
        }
        const errors = { ...state.errors };
        delete errors[id];
        return { errors };
      }
      if (state.errors[id] === message) {
        return state;
      }
      return { errors: { ...state.errors, [id]: message } };
    }),
  discard: (id) =>
    set((state) => {
      if (!(id in state.pending) && !(id in state.errors)) {
        return state;
      }
      const pending = { ...state.pending };
      const errors = { ...state.errors };
      delete pending[id];
      delete errors[id];
      return { pending, errors };
    }),
  discardProject: (projectId) =>
    set((state) => {
      const targetKey = `project:${projectId}`;
      const pending = { ...state.pending };
      const errors = { ...state.errors };
      let changed = false;
      for (const [id, entry] of Object.entries(state.pending)) {
        if (id === targetKey || entry.projectIds.includes(projectId)) {
          delete pending[id];
          delete errors[id];
          changed = true;
        }
      }
      if (targetKey in errors) {
        delete errors[targetKey];
        changed = true;
      }
      return changed ? { pending, errors } : state;
    }),
  discardAll: () => set({ pending: {}, errors: {} }),
}));

const preFlushHooks = new Set<() => void>();

/**
 * 注册在 `flushAllDirty` / `flushProjectEdits` 前同步执行的钩子（如防抖中的富文本编辑器序列化）。
 */
export function registerPreFlush(hook: () => void): () => void {
  preFlushHooks.add(hook);
  return () => {
    preFlushHooks.delete(hook);
  };
}

function runPreFlushHooks(): void {
  for (const hook of preFlushHooks) {
    hook();
  }
}

export function hasPendingEdits(): boolean {
  // 等待写入期间的新输入可能仍在编辑器内，尚未登记到 pending。
  runPreFlushHooks();
  return Object.keys(useDirtyStore.getState().pending).length > 0;
}

/**
 * 依次把全部未落盘的编辑写出去，返回失败的条目。
 *
 * 逐个而不是并行：SQLite 同一时刻只允许一个写入者，并行只会互相等锁。
 * 某一条失败不阻断其余条目；失败列表交给调用方决定如何告知用户，不静默吞掉。
 */
export async function flushAllDirty(
  entries?: Array<[string, DirtyEntry]>,
): Promise<FlushFailure[]> {
  runPreFlushHooks();
  const target = entries ?? Object.entries(useDirtyStore.getState().pending);
  const failures: FlushFailure[] = [];
  for (const [id, { flush }] of target) {
    try {
      await flush();
    } catch (error: unknown) {
      failures.push({ id, error });
    }
  }
  return failures;
}

export async function flushProjectEdits(projectId: string): Promise<void> {
  runPreFlushHooks();
  const entries = Object.entries(useDirtyStore.getState().pending)
    .filter(([, entry]) => entry.projectIds.includes(projectId));
  const [failure] = await flushAllDirty(entries);
  if (failure) {
    throw failure.error;
  }
}
