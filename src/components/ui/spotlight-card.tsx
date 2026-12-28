import * as React from "react";
import { cn } from "@/lib/utils";

/**
 * 复用 React Bits `SpotlightCard` 的零重渲染 CSS 变量光斑机制：
 * 指针坐标直接写入 `--spot-x` / `--spot-y`，配合极柔单色中性光斑，适配亮/暗双主题与减少动态效果偏好。
 */
export function trackSpotlightPointer(event: React.PointerEvent<HTMLElement>) {
  const rect = event.currentTarget.getBoundingClientRect();
  event.currentTarget.style.setProperty("--spot-x", `${event.clientX - rect.left}px`);
  event.currentTarget.style.setProperty("--spot-y", `${event.clientY - rect.top}px`);
}

function SpotlightCard({
  className,
  onPointerMove,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      className={cn(
        "atlas-spotlight rounded-lg border bg-card transition-colors duration-200",
        className,
      )}
      onPointerMove={(event) => {
        trackSpotlightPointer(event);
        onPointerMove?.(event);
      }}
      {...props}
    />
  );
}

function SpotlightItem({
  className,
  onPointerMove,
  ...props
}: React.ComponentProps<"li">) {
  return (
    <li
      className={cn(
        "atlas-spotlight rounded-lg border bg-card transition-colors duration-200",
        className,
      )}
      onPointerMove={(event) => {
        trackSpotlightPointer(event);
        onPointerMove?.(event);
      }}
      {...props}
    />
  );
}

export { SpotlightCard, SpotlightItem };
