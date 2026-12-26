import { create } from "zustand";

/** 把某个实体的未落盘修改写出去的函数。 */
export type Flush = () => Promise<void>;

export interface FlushFailure {
  id: string;
  error: unknown;
}

interface DirtyState {
  /**
   * 尚未落盘的编辑：键是实体 id，值是把它写出去的函数。
   * 这里只记录"谁没保存、怎么保存"，不保存业务数据本身。
   */
  pending: Record<string, Flush>;
  /** 登记或更新一个实体的 flush。编辑器每次产生未保存修改时调用。 */
  register: (id: string, flush: Flush) => void;
  /** 该实体已落盘或编辑器已卸载时调用。 */
  clear: (id: string) => void;
}

export const useDirtyStore = create<DirtyState>((set) => ({
  pending: {},
  register: (id, flush) =>
    set((state) => ({ pending: { ...state.pending, [id]: flush } })),
  clear: (id) =>
    set((state) => {
      if (!(id in state.pending)) {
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
  entries: Array<[string, Flush]> = Object.entries(useDirtyStore.getState().pending),
): Promise<FlushFailure[]> {
  const failures: FlushFailure[] = [];
  for (const [id, flush] of entries) {
    try {
      await flush();
    } catch (error: unknown) {
      failures.push({ id, error });
    }
  }
  return failures;
}
