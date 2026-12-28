import { useEffect, useId, useRef, useState } from "react";
import { AlertCircle } from "lucide-react";

type MermaidApi = (typeof import("mermaid"))["default"];

let mermaidPromise: Promise<MermaidApi> | null = null;
let initializedTheme: "dark" | "neutral" | null = null;

function loadMermaid(): Promise<MermaidApi> {
  if (mermaidPromise === null) {
    mermaidPromise = import("mermaid").then((mod) => mod.default);
  }
  return mermaidPromise;
}

function readIsDark(): boolean {
  return document.documentElement.classList.contains("dark");
}

/**
 * 校验并清洗 Mermaid 生成的 SVG，防止脚本或内联事件进入 DOM（配合 `securityLevel: "strict"`）。
 */
function sanitizeSvgElement(svgString: string): SVGElement | null {
  const parser = new DOMParser();
  const doc = parser.parseFromString(svgString, "image/svg+xml");
  const root = doc.documentElement;
  if (doc.querySelector("parsererror") !== null || root.localName.toLowerCase() !== "svg") {
    return null;
  }
  for (const dangerous of Array.from(root.querySelectorAll("script, iframe, object, embed"))) {
    dangerous.remove();
  }
  for (const el of Array.from(root.querySelectorAll("*"))) {
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      const val = attr.value.trim().toLowerCase();
      if (name.startsWith("on") || ((name === "href" || name === "xlink:href") && val.startsWith("javascript:"))) {
        el.removeAttribute(attr.name);
      }
    }
  }
  return document.importNode(root, true) as unknown as SVGElement;
}

/**
 * 懒加载 Mermaid SVG 预览（A2.5）：
 * - 仅在遇到 ` ```mermaid ` 代码块时按需加载 `mermaid`；
 * - 禁用 HTML 标签与脚本（`securityLevel: "strict"` + `htmlLabels: false`）；
 * - 亮/暗主题切换自动重绘；
 * - 数据库与导出始终保留原始 ` ```mermaid ` 文本真源。
 */
export function MermaidPreview({ code }: { code: string }) {
  const rawId = useId();
  const renderId = `atlas-mermaid-${rawId.replace(/[^a-zA-Z0-9_-]/g, "")}`;
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [isDark, setIsDark] = useState<boolean>(readIsDark);
  const [error, setError] = useState<string | null>(null);
  const [rendering, setRendering] = useState(false);

  useEffect(() => {
    const observer = new MutationObserver(() => setIsDark(readIsDark()));
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const trimmed = code.trim();
    const container = containerRef.current;
    if (!container) {
      return;
    }
    if (trimmed === "") {
      container.replaceChildren();
      setError(null);
      setRendering(false);
      return;
    }

    let cancelled = false;
    setRendering(true);
    setError(null);

    const timer = window.setTimeout(() => {
      void (async () => {
        try {
          const mermaid = await loadMermaid();
          const theme = isDark ? "dark" : "neutral";
          if (initializedTheme !== theme) {
            mermaid.initialize({
              startOnLoad: false,
              securityLevel: "strict",
              suppressErrorRendering: true,
              theme,
            });
            initializedTheme = theme;
          }
          const { svg } = await mermaid.render(`${renderId}-${Date.now()}`, trimmed);
          if (cancelled || !containerRef.current) {
            return;
          }
          const safeSvg = sanitizeSvgElement(svg);
          if (!safeSvg) {
            setError("无法解析生成的 SVG 图表内容。");
            containerRef.current.replaceChildren();
          } else {
            safeSvg.style.maxWidth = "100%";
            safeSvg.style.height = "auto";
            containerRef.current.replaceChildren(safeSvg);
          }
        } catch (err: unknown) {
          if (!cancelled && containerRef.current) {
            containerRef.current.replaceChildren();
            const message = err instanceof Error ? err.message : "语法解析失败";
            setError(message.split("\n")[0] ?? "语法解析失败");
          }
        } finally {
          if (!cancelled) {
            setRendering(false);
          }
        }
      })();
    }, 250);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [code, isDark, renderId]);

  return (
    <div
      contentEditable={false}
      className="border-t bg-background/80 p-3"
      aria-label="Mermaid 图表预览"
    >
      {error !== null ? (
        <div className="flex items-start gap-2 rounded-md border border-destructive/30 bg-destructive/5 px-3 py-2 text-xs text-destructive">
          <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
          <span className="break-all">Mermaid 语法提示：{error}（上方源码已完整保留）</span>
        </div>
      ) : (
        <div className="relative flex min-h-12 items-center justify-center overflow-x-auto">
          {rendering && (
            <span className="absolute top-0 right-0 rounded bg-background/85 px-1.5 py-0.5 text-[10px] text-muted-foreground">
              渲染中…
            </span>
          )}
          <div
            ref={containerRef}
            className="flex w-full justify-center [&_svg]:max-w-full"
          />
        </div>
      )}
    </div>
  );
}
