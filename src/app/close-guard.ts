import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { message } from "@tauri-apps/plugin-dialog";
import { toIpcError } from "@/lib/ipc";
import { flushAllDirty, useDirtyStore, type DirtyEntry } from "@/stores/dirty";

const DIALOG_TITLE = "有修改未能保存";
const MAX_FLUSH_ROUNDS = 5;

function showError(text: string): Promise<unknown> {
  return message(text, { title: DIALOG_TITLE, kind: "error" });
}

function hasNewDirtyEntries(snapshot: Record<string, DirtyEntry>): boolean {
  return Object.entries(useDirtyStore.getState().pending).some(
    ([id, flush]) => snapshot[id] !== flush,
  );
}

/**
 * 关窗前先把全部未落盘的编辑写完（AGENTS.md 4.3 的第三层防丢）。
 *
 * 没有脏数据时完全不拦截，走系统默认的关闭流程；
 * 有脏数据时阻止默认关闭，保存成功并确认期间未产生新脏数据后再销毁窗口；
 * 保存失败则弹原生消息框，窗口留着不关。
 *
 * 不用 `window.alert`：它在 Tauri 的 WebView2 里实测不会弹窗，会把"没存上"这件事吞掉。
 * `destroy()` 需要 capabilities 里的 `core:window:allow-destroy`，消息框需要 `dialog:allow-message`。
 */
export function useCloseGuard(): void {
  useEffect(() => {
    // 关闭被拦截后保存与错误弹窗可能持续几秒，期间再点一次关闭会再触发一次事件。
    // 用它保证同一时刻只有一轮处理，防止并发写同一实体、重复弹窗或重复销毁窗口。
    let flushing = false;

    const unlistenPromise = getCurrentWindow().onCloseRequested(async (event) => {
      const hasDirty = Object.keys(useDirtyStore.getState().pending).length > 0;
      if (!hasDirty && !flushing) {
        return;
      }
      // 不拦截的话窗口会立刻关闭，正在进行的保存就被打断了
      event.preventDefault();
      if (flushing) {
        return;
      }

      flushing = true;
      try {
        for (let round = 0; round < MAX_FLUSH_ROUNDS; round += 1) {
          const snapshot = { ...useDirtyStore.getState().pending };
          const failures = await flushAllDirty(Object.entries(snapshot));
          if (failures.length > 0) {
            // 保存失败时窗口不关闭，把没存上的条目明确告诉用户，由用户决定重试还是放弃
            const details = failures
              .map(({ id, error }) => `- ${id}: ${toIpcError(error).message}`)
              .join("\n");
            await showError(`有 ${failures.length} 处修改未能保存，窗口没有关闭。请处理下方问题，再次关闭窗口即可重试。\n${details}`);
            return;
          }
          // 仅当保存期间未产生新增或更新的脏条目时，才安全销毁窗口
          if (!hasNewDirtyEntries(snapshot)) {
            await getCurrentWindow().destroy();
            return;
          }
        }
        await showError("编辑内容仍在持续变更，窗口暂未关闭，请稍后重试。");
      } catch (error: unknown) {
        await showError(`关闭保存流程异常，窗口没有关闭。\n${toIpcError(error).message}`);
      } finally {
        flushing = false;
      }
    });

    return () => {
      void unlistenPromise.then((unlisten) => {
        unlisten();
      });
    };
  }, []);
}
