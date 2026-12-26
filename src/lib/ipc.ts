import type { AppError } from "@/bindings";

/** 与 `src/bindings.ts` 中 `typedError` 的返回形态一致。 */
export type IpcResult<T> = { status: "ok"; data: T } | { status: "error"; error: AppError };

/** 后端调用失败：`code` 来自后端的 `AppError`，`internal` 表示框架级或未知失败。 */
export class IpcError extends Error {
  readonly code: AppError["code"];

  constructor(code: AppError["code"], message: string) {
    super(message);
    this.name = "IpcError";
    this.code = code;
  }
}

/**
 * 调用一个 tauri-specta 命令并拆包结果，失败时抛出 `IpcError`。
 *
 * 失败有两条来路，必须都处理：
 * 1. 领域错误：后端返回 `{ status: "error", error }`；
 * 2. 框架级失败：权限被拒、参数类型不对、命令不存在。生成的 `typedError` 会把这类
 *    `Error` 实例原样抛出，只能在这里 `catch` 到。
 */
export async function callIpc<T>(invoke: () => Promise<IpcResult<T>>): Promise<T> {
  try {
    const result = await invoke();
    if (result.status === "ok") {
      return result.data;
    }
    throw new IpcError(result.error.code, result.error.message);
  } catch (err: unknown) {
    throw toIpcError(err);
  }
}

/** 把任意失败值归一为 `IpcError`，保证界面层只需面对一种错误类型。 */
export function toIpcError(err: unknown): IpcError {
  if (err instanceof IpcError) {
    return err;
  }
  if (err instanceof Error) {
    return new IpcError("internal", err.message === "" ? err.name : err.message);
  }
  return new IpcError("internal", typeof err === "string" ? err : "发生未知错误");
}
