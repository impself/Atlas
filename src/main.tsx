import { QueryClientProvider } from "@tanstack/react-query";
import { MotionConfig } from "motion/react";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "react-router-dom";
import { queryClient } from "@/app/query-client";
import { router } from "@/app/router";
import { applyTheme, useUiStore } from "@/stores/ui";
import "./index.css";

// 首帧渲染前应用主题偏好，避免闪烁
applyTheme(useUiStore.getState().theme);

const rootElement = document.getElementById("root");
if (!rootElement) {
  throw new Error("Root container #root not found");
}

createRoot(rootElement).render(
  <StrictMode>
    <MotionConfig reducedMotion="user">
      <QueryClientProvider client={queryClient}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </MotionConfig>
  </StrictMode>,
);
