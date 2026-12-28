import { useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { message } from "@tauri-apps/plugin-dialog";
import { toIpcError } from "@/lib/ipc";
import { flushAllDirty, useDirtyStore, type DirtyEntry } from "@/stores/dirty";

const DIALOG_TITLE = "有修改未能保存";
const MAX_FLUSH_ROUNDS = 5;
/** 与 Rust 侧 `src-tauri/src/lib.rs` 中 `TRAY_QUIT_EVENT` 保持一致。 */
const TRAY_QUIT_EVENT = "atlas://request-quit";

function showError(text: string): Promise<unknown> {
  return message(text, { title: DIALOG_TITLE, kind: "error" });
}

function hasNewDirtyEntries(snapshot: Record<string, DirtyEntry>): boolean {
  return Object.entries(useDirtyStore.getState().pending).some(
    ([id, flush]) => snapshot[id] !== flush,
  );
}

async function revealWindow(): Promise<void> {
  const win = getCurrentWindow();
  await win.unminimize();
  await win.show();
  await win.setFocus();
}

/**
 * 窗口关闭/托盘退出前的统一防丢守卫（AGENTS.md 4.3 第三层防丢）：
 * - 点击右上角 `×` 或 `Alt+F4`（`onCloseRequested`）：先 flush 全部脏数据，完成后隐藏到右下角托盘；
 * - 托盘右键「退出 Atlas」（`atlas://request-quit`）：先 flush 全部脏数据，完成后销毁窗口并退出进程；
 * - 任意路径保存失败时均保留窗口在前台并弹出原生消息框，绝不丢弃未落盘修改。
 */
export function useCloseGuard(): void {
  useEffect(() => {
    const appWindow = getCurrentWindow();
    // 关闭/退出流程可能因保存或错误弹窗持续数秒，用同一把锁防止重入并发写同一实体。
    let flushing = false;

    const flushAndFinish = async (mode: "hide" | "quit"): Promise<void> => {
      if (flushing) {
        return;
      }
      const actionLabel = mode === "quit" ? "退出" : "隐藏到托盘";
      const hasDirty = Object.keys(useDirtyStore.getState().pending).length > 0;
      if (!hasDirty) {
        if (mode === "quit") {
          await appWindow.destroy();
        } else {
          await appWindow.hide();
        }
        return;
      }

      flushing = true;
      try {
        for (let round = 0; round < MAX_FLUSH_ROUNDS; round += 1) {
          const snapshot = { ...useDirtyStore.getState().pending };
          const failures = await flushAllDirty(Object.entries(snapshot));
          if (failures.length > 0) {
            // 托盘退出时窗口可能处于隐藏态，必须先拉回前台再弹错让用户可见
            if (mode === "quit") {
              await revealWindow();
            }
            const details = failures
              .map(({ id, error }) => `- ${id}: ${toIpcError(error).message}`)
              .join("\n");
            await showError(`有 ${failures.length} 处修改未能保存，暂未${actionLabel}。请处理下方问题后重试。\n${details}`);
            return;
          }
          // 仅当保存期间未产生新增或更新的脏条目时，才安全隐藏或销毁窗口
          if (!hasNewDirtyEntries(snapshot)) {
            if (mode === "quit") {
              await appWindow.destroy();
            } else {
              await appWindow.hide();
            }
            return;
          }
        }
        if (mode === "quit") {
          await revealWindow();
        }
        await showError(`编辑内容仍在持续变更，暂未${actionLabel}，请稍后重试。`);
      } catch (error: unknown) {
        if (mode === "quit") {
          await revealWindow();
        }
        await showError(`保存流程异常，暂未${actionLabel}。\n${toIpcError(error).message}`);
      } finally {
        flushing = false;
      }
    };

    const unlistenClosePromise = appWindow.onCloseRequested(async (event) => {
      event.preventDefault();
      await flushAndFinish("hide");
    });

    const unlistenQuitPromise = listen(TRAY_QUIT_EVENT, () => {
      void flushAndFinish("quit");
    });

    return () => {
      void unlistenClosePromise.then((unlisten) => {
        unlisten();
      });
      void unlistenQuitPromise.then((unlisten) => {
        unlisten();
      });
    };
  }, []);
}
