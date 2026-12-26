import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { appDataDir, join } from "@tauri-apps/api/path";
import Image from "@tiptap/extension-image";
import {
  NodeViewWrapper,
  ReactNodeViewRenderer,
  type NodeViewProps,
} from "@tiptap/react";
import { ImageOff } from "lucide-react";

let cachedAppDataDir: Promise<string> | null = null;

function getAppDataDirOnce(): Promise<string> {
  if (cachedAppDataDir === null) {
    cachedAppDataDir = appDataDir();
  }
  return cachedAppDataDir;
}

function isRelativeAssetPath(src: string): boolean {
  return src.startsWith("assets/") && !src.includes("..");
}

function RelativeImageNodeView({ node, selected }: NodeViewProps) {
  const rawSrc = typeof node.attrs.src === "string" ? node.attrs.src : "";
  const alt = typeof node.attrs.alt === "string" ? node.attrs.alt : "";
  const [resolvedUrl, setResolvedUrl] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let active = true;
    setFailed(false);

    if (rawSrc === "") {
      setResolvedUrl(null);
      return;
    }

    if (isRelativeAssetPath(rawSrc)) {
      const segments = rawSrc.split("/");
      void getAppDataDirOnce()
        .then((dir) => join(dir, ...segments))
        .then((fullPath) => {
          if (active) {
            setResolvedUrl(convertFileSrc(fullPath));
          }
        })
        .catch(() => {
          if (active) {
            setFailed(true);
          }
        });
    } else if (rawSrc.startsWith("https://") || rawSrc.startsWith("http://")) {
      setResolvedUrl(rawSrc);
    } else {
      setFailed(true);
    }

    return () => {
      active = false;
    };
  }, [rawSrc]);

  return (
    <NodeViewWrapper className="my-3 block">
      <figure
        className={`inline-block max-w-full overflow-hidden rounded-lg border bg-muted/30 ${
          selected ? "ring-2 ring-ring" : ""
        }`}
      >
        {failed ? (
          <div className="flex items-center gap-2 px-4 py-3 text-xs text-muted-foreground">
            <ImageOff className="size-4" />
            <span>无法加载图片：{rawSrc}</span>
          </div>
        ) : resolvedUrl !== null ? (
          <img
            src={resolvedUrl}
            alt={alt}
            className="block max-h-[480px] max-w-full object-contain"
            onError={() => setFailed(true)}
          />
        ) : (
          <div className="px-4 py-3 text-xs text-muted-foreground">加载图片中…</div>
        )}
      </figure>
    </NodeViewWrapper>
  );
}

/**
 * 隔离相对路径图片的 Tiptap Image 扩展（AGENTS.md 4.2）：
 * 模型层 `node.attrs.src` 始终保持 `assets/<hash>.<ext>`，仅渲染层动态转换为 `asset:` URL。
 */
export const RelativeImage = Image.extend({
  addNodeView() {
    return ReactNodeViewRenderer(RelativeImageNodeView);
  },
});
