import { useEffect, useMemo } from "react";
import CodeBlockLowlight from "@tiptap/extension-code-block-lowlight";
import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import { Markdown } from "@tiptap/markdown";
import { EditorContent, ReactNodeViewRenderer, useEditor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { common, createLowlight } from "lowlight";
import { CodeBlockView } from "@/components/editor/code-block-view";
import { RelativeImage } from "@/components/editor/relative-image";
import { cn } from "@/lib/utils";
import { normalizeWhitespace, type ReadingFontSize } from "./reading-helpers";

const lowlight = createLowlight(common);

const ReadOnlyCodeBlock = CodeBlockLowlight.extend({
  addNodeView() {
    return ReactNodeViewRenderer(CodeBlockView);
  },
});

export interface HighlightAnchor {
  blockId: string;
  blockText: string;
  quote?: string;
  occurrence?: number;
  nonce: number;
}

interface MarkdownViewerProps {
  markdown: string;
  fontSize?: ReadingFontSize;
  className?: string;
  highlight?: HighlightAnchor | null;
  onHighlightNotFound?: () => void;
}

const FONT_CLASS: Record<ReadingFontSize, string> = {
  sm: "text-[14px] leading-6",
  md: "text-[16px] leading-7",
  lg: "text-[18px] leading-8",
};

/** 收集节点下所有文本节点及其去空白后的字符区间，用于跨节点精确匹配引文。 */
function findMatchingRange(
  root: HTMLElement,
  needleRaw: string,
  occurrence = 0,
): { element: HTMLElement | null; range: Range | null } {
  const needle = normalizeWhitespace(needleRaw);
  if (!needle) {
    return { element: null, range: null };
  }

  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const chars: Array<{ node: Text; offset: number; ch: string }> = [];
  let compact = "";

  let current = walker.nextNode();
  while (current) {
    if (current instanceof Text) {
      const value = current.nodeValue ?? "";
      for (let i = 0; i < value.length; i += 1) {
        const ch = value[i] ?? "";
        if (!/\s/.test(ch)) {
          chars.push({ node: current, offset: i, ch });
          compact += ch;
        }
      }
    }
    current = walker.nextNode();
  }

  let searchFrom = 0;
  let matchIdx = -1;
  for (let hit = 0; hit <= occurrence; hit += 1) {
    matchIdx = compact.indexOf(needle, searchFrom);
    if (matchIdx === -1) {
      break;
    }
    searchFrom = matchIdx + Math.max(1, needle.length);
  }
  if (matchIdx === -1) {
    return { element: null, range: null };
  }

  const startEntry = chars[matchIdx];
  const endEntry = chars[matchIdx + needle.length - 1];
  if (!startEntry || !endEntry) {
    return { element: null, range: null };
  }

  const range = document.createRange();
  range.setStart(startEntry.node, startEntry.offset);
  range.setEnd(endEntry.node, endEntry.offset + 1);
  const parent = startEntry.node.parentElement?.closest("p, h1, h2, h3, h4, h5, h6, pre, blockquote, table, li");
  return {
    element: parent instanceof HTMLElement ? parent : startEntry.node.parentElement,
    range,
  };
}

/**
 * 阅读馆离线只读 Markdown 渲染器（复用 Tiptap v3 + RelativeImage）。
 * 模型与落盘始终只保存干净 Markdown 与 `assets/<hash>.<ext>` 相对路径。
 */
export function MarkdownViewer({
  markdown,
  fontSize = "md",
  className,
  highlight,
  onHighlightNotFound,
}: MarkdownViewerProps) {
  const extensions = useMemo(
    () => [
      StarterKit.configure({
        codeBlock: false,
      }),
      ReadOnlyCodeBlock.configure({
        lowlight,
      }),
      Table.configure({
        resizable: false,
      }),
      TableRow,
      TableHeader,
      TableCell,
      RelativeImage.configure({
        inline: false,
      }),
      Markdown.configure({
        markedOptions: { gfm: true, breaks: false },
      }),
    ],
    [],
  );

  const editor = useEditor({
    extensions,
    content: markdown,
    contentType: "markdown",
    editable: false,
    immediatelyRender: false,
  });

  useEffect(() => {
    if (!editor || editor.isDestroyed) {
      return;
    }
    editor.commands.setContent(markdown, { contentType: "markdown" });
  }, [editor, markdown]);

  useEffect(() => {
    if (!editor || !highlight) {
      return;
    }
    const root = editor.view.dom;
    if (!(root instanceof HTMLElement)) {
      return;
    }
    const previous = root.querySelectorAll(".atlas-quote-highlight");
    previous.forEach((node) => node.classList.remove("atlas-quote-highlight"));

    const targetText = highlight.quote?.trim() || highlight.blockText.trim();
    const block = findMatchingRange(root, highlight.blockText, 0).element;
    const anchored = block ? findMatchingRange(block, targetText, highlight.occurrence ?? 0) : null;
    const { element, range } = anchored?.element
      ? anchored
      : findMatchingRange(root, targetText, highlight.occurrence ?? 0);
    if (!element) {
      if (block) {
        block.classList.add("atlas-quote-highlight");
        block.scrollIntoView({ behavior: "smooth", block: "center" });
        return;
      }
      onHighlightNotFound?.();
      return;
    }

    element.classList.add("atlas-quote-highlight");
    element.scrollIntoView({ behavior: "smooth", block: "center" });
    if (range) {
      const sel = window.getSelection();
      if (sel) {
        sel.removeAllRanges();
        sel.addRange(range);
      }
    }
  }, [editor, highlight, onHighlightNotFound]);

  return (
    <div
      className={cn(
        "atlas-markdown-viewer atlas-prose max-w-none select-text",
        FONT_CLASS[fontSize],
        className,
      )}
    >
      <EditorContent editor={editor} />
    </div>
  );
}
