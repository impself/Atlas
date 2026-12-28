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
  /** 登记或更新一个实体的 flush。编辑器每次产生未保存修改时调用。 */
  register: (id: string, entry: DirtyEntry) => void;
  /** 只取消已保存的登记，保留同一实体更新的登记。 */
  clear: (id: string, flush: Flush) => void;
}

export const useDirtyStore = create<DirtyState>((set) => ({
  pending: {},
  register: (id, entry) =>
    set((state) => ({ pending: { ...state.pending, [id]: entry } })),
  clear: (id, flush) =>
    set((state) => {
      if (state.pending[id]?.flush !== flush) {
        return state;
      }
      const pending = { ...state.pending };
      delete pending[id];
      return { pending };
    }),
}));

/**
 * 依次把全部未落盘的编辑写出去，返回失败的条目。
 *
 * 逐个而不是并行：SQLite 同一时刻只允许一个写入者，并行只会互相等锁。
 * 某一条失败不阻断其余条目；失败列表交给调用方决定如何告知用户，不静默吞掉。
 */
export async function flushAllDirty(
  entries: Array<[string, DirtyEntry]> = Object.entries(useDirtyStore.getState().pending),
): Promise<FlushFailure[]> {
  const failures: FlushFailure[] = [];
  for (const [id, { flush }] of entries) {
    try {
      await flush();
    } catch (error: unknown) {
      failures.push({ id, error });
    }
  }
  return failures;
}

export async function flushProjectEdits(projectId: string): Promise<void> {
  const entries = Object.entries(useDirtyStore.getState().pending)
    .filter(([, entry]) => entry.projectIds.includes(projectId));
  const [failure] = await flushAllDirty(entries);
  if (failure) {
    throw failure.error;
  }
}
