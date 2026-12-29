import { QueryClient } from "@tanstack/react-query";

/**
 * 全应用唯一的 QueryClient。
 * 本地 SQLite 没有服务端那种"稍后可能成功"的抖动：关闭自动重试，避免把真实错误
 * 掩盖成一直在转；也没有需要同步的远端，所以窗口重新聚焦时不重取。
 */
export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      networkMode: "always",
      retry: 0,
      staleTime: 30_000,
      refetchOnWindowFocus: false,
    },
    mutations: {
      networkMode: "always",
    },
  },
});
