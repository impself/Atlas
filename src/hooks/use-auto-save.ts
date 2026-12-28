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
const RETRY_DELAYS_MS = [2000, 4000, 8000, 15000] as const;

/**
 * 三层防丢自动保存 Hook（AGENTS.md 4.3）：
 * 1. 输入变化后防抖 500ms 落盘；
 * 2. 切换实体 `entityId` 时强制 flush 上一个实体的未落盘改动；
 * 3. 组件卸载 `unmount` 时强制 flush；
 * 4. 同步登记进 `useDirtyStore`，关窗 `onCloseRequested` 守卫等待全部落盘完成；
 * 5. 非 `not_found` 保存失败按退避自动重试，失败状态跨切换保留在 `useDirtyStore.errors`。
 */
export function useAutoSave<T>({ dirtyKey, onSave, delayMs = 500 }: UseAutoSaveOptions<T>) {
  const [saveState, setSaveState] = useState<SaveState>("idle");
  const [saveError, setSaveError] = useState<string | null>(null);

  const timersRef = useRef<Map<string, number>>(new Map());
  const retryTimersRef = useRef<Map<string, number>>(new Map());
  const retryCountsRef = useRef<Map<string, number>>(new Map());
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

  const clearRetryTimer = useCallback((key: string) => {
    const timer = retryTimersRef.current.get(key);
    if (timer !== undefined) {
      window.clearTimeout(timer);
      retryTimersRef.current.delete(key);
    }
  }, []);

  const executeFlush = useCallback(
    async (key: string): Promise<void> => {
      clearTimer(key);
      clearRetryTimer(key);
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
          retryCountsRef.current.delete(key);
          useDirtyStore.getState().clear(key, task.flush);
          if (!pendingRef.current.has(key) && mountedRef.current && dirtyKeyRef.current === key) {
            setSaveState("saved");
          }
        } catch (err: unknown) {
          const ipcErr = toIpcError(err);
          const stillActive = useDirtyStore.getState().pending[key]?.flush === task.flush;
          if (stillActive) {
            pendingRef.current.set(key, task);
            useDirtyStore.getState().setError(key, ipcErr.message);
            const attempt = retryCountsRef.current.get(key) ?? 0;
            if (
              mountedRef.current &&
              ipcErr.code !== "not_found" &&
              attempt < RETRY_DELAYS_MS.length
            ) {
              const delay = RETRY_DELAYS_MS[attempt] ?? 15000;
              retryCountsRef.current.set(key, attempt + 1);
              const timer = window.setTimeout(() => {
                retryTimersRef.current.delete(key);
                void executeFlush(key).catch(() => {
                  // 错误已写入 useDirtyStore.errors 并保留等待下次重试或关窗守卫处理
                });
              }, delay);
              retryTimersRef.current.set(key, timer);
            }
          }
          if (stillActive && mountedRef.current && dirtyKeyRef.current === key) {
            setSaveState("error");
            setSaveError(ipcErr.message);
          }
          throw err;
        }
      })().finally(() => savesInFlight.delete(key));
      savesInFlight.set(key, saving);
      await saving;
    },
    [clearRetryTimer, clearTimer],
  );

  const schedule = useCallback(
    (entityId: string, payload: T, ...projectIds: (string | null)[]) => {
      const key = dirtyKeyRef.current;
      clearTimer(key);
      clearRetryTimer(key);
      retryCountsRef.current.delete(key);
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
          // 错误已记录到 saveError 与 useDirtyStore.errors
        });
      }, delayMs);
      timersRef.current.set(key, timer);
    },
    [clearRetryTimer, clearTimer, delayMs, executeFlush],
  );

  const cancel = useCallback(
    (targetKey?: string) => {
      const key = targetKey ?? dirtyKeyRef.current;
      clearTimer(key);
      clearRetryTimer(key);
      retryCountsRef.current.delete(key);
      pendingRef.current.delete(key);
      useDirtyStore.getState().discard(key);
      if (mountedRef.current && dirtyKeyRef.current === key) {
        setSaveState("idle");
        setSaveError(null);
      }
    },
    [clearRetryTimer, clearTimer],
  );

  const flushNow = useCallback(async () => {
    await executeFlush(dirtyKeyRef.current);
  }, [executeFlush]);

  // 切换实体（dirtyKey 变化）时先 flush 上一个实体的脏数据，并恢复目标实体既有错误提示
  useEffect(() => {
    const prevKey = dirtyKeyRef.current;
    if (prevKey !== dirtyKey) {
      if (pendingRef.current.has(prevKey)) {
        void executeFlush(prevKey).catch(() => {
          // 保留 error 供全局提示条与关窗守卫继续保护
        });
      }
      dirtyKeyRef.current = dirtyKey;
      const existingError = useDirtyStore.getState().errors[dirtyKey];
      if (existingError !== undefined) {
        setSaveState("error");
        setSaveError(existingError);
      } else {
        setSaveState("idle");
        setSaveError(null);
      }
    }
  }, [dirtyKey, executeFlush]);

  // 卸载时清理重试定时器并强制 flush 全部挂起键
  useEffect(() => {
    mountedRef.current = true;
    const pending = pendingRef.current;
    const retryTimers = retryTimersRef.current;
    return () => {
      mountedRef.current = false;
      for (const timer of retryTimers.values()) {
        window.clearTimeout(timer);
      }
      retryTimers.clear();
      for (const key of pending.keys()) {
        void executeFlush(key).catch(() => {
          // 失败条目保留在 pending 与 dirtyStore 中，等待全局提示条与关窗守卫处理
        });
      }
    };
  }, [executeFlush]);

  return { schedule, flushNow, cancel, saveState, saveError };
}
