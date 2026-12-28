import { useEffect, useState } from "react";

/** 返回延迟稳定后的值，用于列表搜索框防抖，避免每敲一字发一次 IPC。 */
export function useDebouncedValue<T>(value: T, delayMs = 200): T {
  const [debounced, setDebounced] = useState(value);

  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delayMs);
    return () => window.clearTimeout(timer);
  }, [value, delayMs]);

  return debounced;
}
