import { useCallback, useEffect, useRef, useState } from "react";
import { toIpcError } from "@/lib/ipc";
import { useDirtyStore, type Flush } from "@/stores/dirty";

export type SaveState = "idle" | "dirty" | "saving" | "saved" | "error";

interface UseAutoSaveOptions<T> {
  /** 脏状态注册键（通常为 `project:<id>` / `pitfall:<id>` 等）。 */
  dirtyKey: string;
  /** 实际落盘函数，必须只针对传入的 `id` 与 `payload` 写入。 */
  onSave: (entityId: string, payload: T) => Promise<void>;
  /** 防抖延迟，默认 500ms（AGENTS.md 4.3）。 */
  delayMs?: number;
}

interface PendingPayload<T> {
  entityId: string;
  payload: T;
  flush: Flush;
}

// 切换页面后同一条记录可能由新的编辑器接管，写入顺序仍按记录编号维护。
const savesInFlight = new Map<string, Promise<void>>();

/**
 * 三层防丢自动保存 Hook（AGENTS.md 4.3）：
 * 1. 输入变化后防抖 500ms 落盘；
 * 2. 切换实体 `entityId` 时强制 flush 上一个实体的未落盘改动；
 * 3. 组件卸载 `unmount` 时强制 flush；
 * 4. 同步登记进 `useDirtyStore`，关窗 `onCloseRequested` 守卫等待全部落盘完成。
 */
export function useAutoSave<T>({ dirtyKey, onSave, delayMs = 500 }: UseAutoSaveOptions<T>) {
  const [saveState, setSaveState] = useState<SaveState>("idle");
  const [saveError, setSaveError] = useState<string | null>(null);

  const timersRef = useRef<Map<string, number>>(new Map());
  const pendingRef = useRef<Map<string, PendingPayload<T>>>(new Map());
  const onSaveRef = useRef(onSave);
  const dirtyKeyRef = useRef(dirtyKey);
  const mountedRef = useRef(true);

  useEffect(() => {
    onSaveRef.current = onSave;
  }, [onSave]);

  const clearTimer = useCallback((key: string) => {
    const timer = timersRef.current.get(key);
    if (timer !== undefined) {
      window.clearTimeout(timer);
      timersRef.current.delete(key);
    }
  }, []);

  const executeFlush = useCallback(
    async (key: string): Promise<void> => {
      clearTimer(key);
      let active = savesInFlight.get(key);
      while (active) {
        await active;
        active = savesInFlight.get(key);
      }
      const task = pendingRef.current.get(key);
      if (!task) {
        return;
      }
      clearTimer(key);
      pendingRef.current.delete(key);
      if (useDirtyStore.getState().pending[key]?.flush !== task.flush) {
        return;
      }
      if (mountedRef.current && dirtyKeyRef.current === key) {
        setSaveState("saving");
        setSaveError(null);
      }
      const saving = (async () => {
        try {
          await onSaveRef.current(task.entityId, task.payload);
          useDirtyStore.getState().clear(key, task.flush);
          if (!pendingRef.current.has(key) && mountedRef.current && dirtyKeyRef.current === key) {
            setSaveState("saved");
          }
        } catch (err: unknown) {
          if (useDirtyStore.getState().pending[key]?.flush === task.flush) {
            pendingRef.current.set(key, task);
          }
          if (mountedRef.current && dirtyKeyRef.current === key) {
            setSaveState("error");
            setSaveError(toIpcError(err).message);
          }
          throw err;
        }
      })().finally(() => savesInFlight.delete(key));
      savesInFlight.set(key, saving);
      await saving;
    },
    [clearTimer],
  );

  const schedule = useCallback(
    (entityId: string, payload: T, ...projectIds: (string | null)[]) => {
      const key = dirtyKeyRef.current;
      clearTimer(key);
      const flush = () => executeFlush(key);
      pendingRef.current.set(key, { entityId, payload, flush });
      // 每次产生新修改都注册新的函数引用，使 close-guard 能感知保存期间的新改动
      useDirtyStore.getState().register(key, { flush, projectIds });
      if (mountedRef.current) {
        setSaveState("dirty");
        setSaveError(null);
      }
      const timer = window.setTimeout(() => {
        void executeFlush(key).catch(() => {
          // 错误已记录到 saveError 与 saveState
        });
      }, delayMs);
      timersRef.current.set(key, timer);
    },
    [clearTimer, delayMs, executeFlush],
  );

  const flushNow = useCallback(async () => {
    await executeFlush(dirtyKeyRef.current);
  }, [executeFlush]);

  // 切换实体（dirtyKey 变化）时先 flush 上一个实体的脏数据
  useEffect(() => {
    const prevKey = dirtyKeyRef.current;
    if (prevKey !== dirtyKey) {
      if (pendingRef.current.has(prevKey)) {
        void executeFlush(prevKey).catch(() => {
          // 保留 error 供关窗守卫继续保护
        });
      }
      dirtyKeyRef.current = dirtyKey;
      setSaveState("idle");
      setSaveError(null);
    }
  }, [dirtyKey, executeFlush]);

  // 卸载时强制 flush 全部挂起键
  useEffect(() => {
    mountedRef.current = true;
    const pending = pendingRef.current;
    return () => {
      mountedRef.current = false;
      for (const key of pending.keys()) {
        void executeFlush(key).catch(() => {
          // 失败条目保留在 pending 与 dirtyStore 中，等待关窗守卫拦截重试
        });
      }
    };
  }, [executeFlush]);

  return { schedule, flushNow, saveState, saveError };
}
