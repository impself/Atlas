import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import CodeBlockLowlight from "@tiptap/extension-code-block-lowlight";
import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import { Markdown } from "@tiptap/markdown";
import { EditorContent, ReactNodeViewRenderer, useEditor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { common, createLowlight } from "lowlight";
import {
  Bold,
  Code,
  Code2,
  Eye,
  FileCode2,
  Heading2,
  Heading3,
  ImagePlus,
  Italic,
  List,
  ListOrdered,
  ListTree,
  Quote,
  Table2,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { IpcError, toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { registerPreFlush } from "@/stores/dirty";
import { CodeBlockView } from "./code-block-view";
import { RelativeImage } from "./relative-image";

const lowlight = createLowlight(common);

const EnhancedCodeBlock = CodeBlockLowlight.extend({
  addNodeView() {
    return ReactNodeViewRenderer(CodeBlockView);
  },
});

const ALLOWED_IMAGE_MIMES = new Map<string, string>([
  ["image/png", "png"],
  ["image/jpeg", "jpg"],
  ["image/webp", "webp"],
  ["image/gif", "gif"],
]);

interface TocHeading {
  index: number;
  level: 1 | 2 | 3;
  text: string;
}

/** 从 Markdown 原文提取 H1–H3 标题（跳过代码围栏内部的 `#` 注释）。 */
function extractHeadings(markdown: string): TocHeading[] {
  const headings: TocHeading[] = [];
  let inFence = false;
  let index = 0;
  for (const line of markdown.split(/\r?\n/)) {
    const trimmed = line.trimStart();
    if (trimmed.startsWith("```") || trimmed.startsWith("~~~")) {
      inFence = !inFence;
      continue;
    }
    if (inFence) {
      continue;
    }
    const match = /^(#{1,3})\s+(.+)$/.exec(trimmed);
    if (match && match[1] && match[2]) {
      const level = match[1].length as 1 | 2 | 3;
      headings.push({ index, level, text: match[2].trim() });
      index += 1;
    }
  }
  return headings;
}

function toRawAppError(err: unknown): IpcError {
  if (
    typeof err === "object" &&
    err !== null &&
    "code" in err &&
    "message" in err &&
    typeof err.code === "string" &&
    typeof err.message === "string"
  ) {
    switch (err.code) {
      case "validation":
      case "not_found":
      case "conflict":
      case "cancelled":
      case "db":
      case "internal":
        return new IpcError(err.code, err.message);
    }
  }
  return toIpcError(err);
}

async function uploadImageFile(file: File): Promise<string> {
  const ext = ALLOWED_IMAGE_MIMES.get(file.type) ?? null;
  const buffer = await file.arrayBuffer();
  const headers: Record<string, string> = {};
  if (ext !== null) {
    headers["x-ext-hint"] = ext;
  }
  try {
    return await invoke<string>("save_image_asset_raw", buffer, { headers });
  } catch (err: unknown) {
    throw toRawAppError(err);
  }
}

interface MarkdownEditorProps {
  /** 实体唯一标识：变更时强制重置编辑器文档并同步最新 Markdown。 */
  docKey: string;
  value: string;
  onChange: (markdown: string) => void;
  placeholder?: string;
  compact?: boolean;
  /** 是否显示长文目录（TOC）开关（知识库默认开启）。 */
  enableToc?: boolean;
  className?: string;
}

/**
 * 纯净 GFM Markdown 单一真源编辑器（Tiptap v3 + `@tiptap/markdown`）。
 * 支持标题/列表/引用/表格/代码高亮与语言切换/一键复制/图片放大、源码编辑与长文目录。
 */
export function MarkdownEditor({
  docKey,
  value,
  onChange,
  placeholder = "支持 Markdown 语法、代码块与直接粘贴截图…",
  compact = false,
  enableToc = false,
  className,
}: MarkdownEditorProps) {
  const onChangeRef = useRef(onChange);
  const lastEmittedRef = useRef<string>(value);
  const lastDocKeyRef = useRef<string>(docKey);
  const mountedRef = useRef(true);
  const sourceModeRef = useRef(false);
  const serializeTimerRef = useRef<number | null>(null);
  const pendingSerializeRef = useRef(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const contentContainerRef = useRef<HTMLDivElement | null>(null);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const [sourceMode, setSourceMode] = useState(false);
  const [sourceDraft, setSourceDraft] = useState(value);
  const [tocOpen, setTocOpen] = useState(false);

  useEffect(() => {
    onChangeRef.current = onChange;
  }, [onChange]);

  useEffect(() => {
    sourceModeRef.current = sourceMode;
  }, [sourceMode]);

  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        codeBlock: false,
      }),
      EnhancedCodeBlock.configure({
        lowlight,
      }),
      Table.configure({
        resizable: false,
      }),
      TableRow,
      TableHeader,
      TableCell,
      RelativeImage.configure({
        allowBase64: false,
        inline: false,
      }),
      Markdown.configure({
        indentation: { style: "space", size: 2 },
      }),
    ],
    content: value,
    contentType: "markdown",
    editorProps: {
      attributes: {
        class: cn(
          "atlas-prose w-full outline-none",
          compact ? "min-h-24 px-3 py-2 text-sm" : "min-h-56 px-4 py-3 text-sm",
        ),
        "data-placeholder": placeholder,
      },
      transformPastedHTML: (html) => {
        // 严禁粘贴网页时将外部 http(s):// 或 data: 图片地址写入数据库（AGENTS.md 4.2）
        const doc = new DOMParser().parseFromString(html, "text/html");
        let stripped = 0;
        for (const img of Array.from(doc.querySelectorAll("img"))) {
          const src = (img.getAttribute("src") ?? "").trim();
          if (src !== "" && (!src.startsWith("assets/") || src.includes(".."))) {
            const alt = img.getAttribute("alt")?.trim();
            const replacement = doc.createTextNode(
              alt ? `[外部图片已忽略：${alt}]` : "[外部图片已忽略，请直接粘贴截图]",
            );
            img.replaceWith(replacement);
            stripped += 1;
          }
        }
        if (stripped > 0) {
          setUploadError(`已过滤 ${stripped} 张外部图片链接，请直接粘贴截图以保存到本地 assets/。`);
        }
        return doc.body.innerHTML;
      },
      handlePaste: (view, event) => {
        const items = event.clipboardData?.items;
        if (!items) {
          return false;
        }
        const imageFiles: File[] = [];
        for (const item of Array.from(items)) {
          if (item.kind === "file" && ALLOWED_IMAGE_MIMES.has(item.type)) {
            const file = item.getAsFile();
            if (file) {
              imageFiles.push(file);
            }
          }
        }
        if (imageFiles.length === 0) {
          return false;
        }
        event.preventDefault();
        const pasteDocKey = lastDocKeyRef.current;
        void (async () => {
          setUploadError(null);
          for (const file of imageFiles) {
            try {
              const relPath = await uploadImageFile(file);
              if (!mountedRef.current || lastDocKeyRef.current !== pasteDocKey || view.isDestroyed) {
                return;
              }
              const { schema } = view.state;
              const imageType = schema.nodes.image;
              if (imageType) {
                const node = imageType.create({ src: relPath, alt: file.name || "截图" });
                view.dispatch(view.state.tr.replaceSelectionWith(node));
              }
            } catch (err: unknown) {
              if (mountedRef.current) {
                setUploadError(toIpcError(err).message);
              }
            }
          }
        })();
        return true;
      },
    },
    onBlur: ({ editor: activeEditor }) => {
      if (pendingSerializeRef.current && !activeEditor.isDestroyed) {
        if (serializeTimerRef.current !== null) {
          window.clearTimeout(serializeTimerRef.current);
          serializeTimerRef.current = null;
        }
        pendingSerializeRef.current = false;
        const md = activeEditor.getMarkdown();
        lastEmittedRef.current = md;
        if (sourceModeRef.current) {
          setSourceDraft(md);
        }
        onChangeRef.current(md);
      }
    },
    onUpdate: ({ editor: activeEditor }) => {
      pendingSerializeRef.current = true;
      if (serializeTimerRef.current !== null) {
        window.clearTimeout(serializeTimerRef.current);
      }
      serializeTimerRef.current = window.setTimeout(() => {
        serializeTimerRef.current = null;
        if (!pendingSerializeRef.current || activeEditor.isDestroyed) {
          return;
        }
        pendingSerializeRef.current = false;
        const md = activeEditor.getMarkdown();
        lastEmittedRef.current = md;
        if (sourceModeRef.current) {
          setSourceDraft(md);
        }
        onChangeRef.current(md);
      }, 120);
    },
  });

  // 注册关窗/备份/导出前的同步序列化钩子，与防抖序列化配合避免按键丢失
  useEffect(() => {
    mountedRef.current = true;
    const flushPending = () => {
      if (serializeTimerRef.current !== null) {
        window.clearTimeout(serializeTimerRef.current);
        serializeTimerRef.current = null;
      }
      if (pendingSerializeRef.current && editor && !editor.isDestroyed) {
        pendingSerializeRef.current = false;
        const md = editor.getMarkdown();
        lastEmittedRef.current = md;
        onChangeRef.current(md);
      }
    };
    const unregister = registerPreFlush(flushPending);
    return () => {
      mountedRef.current = false;
      unregister();
      flushPending();
    };
  }, [editor]);

  // 切换文档或外部值显著更新时重新灌入 Markdown（避免回声循环破坏光标）
  useEffect(() => {
    if (!editor) {
      return;
    }
    if (lastDocKeyRef.current !== docKey) {
      if (serializeTimerRef.current !== null) {
        window.clearTimeout(serializeTimerRef.current);
        serializeTimerRef.current = null;
      }
      pendingSerializeRef.current = false;
      lastDocKeyRef.current = docKey;
      lastEmittedRef.current = value;
      setSourceDraft(value);
      editor.commands.setContent(value, { contentType: "markdown", emitUpdate: false });
      return;
    }
    if (value !== lastEmittedRef.current) {
      lastEmittedRef.current = value;
      setSourceDraft(value);
      editor.commands.setContent(value, { contentType: "markdown", emitUpdate: false });
    }
  }, [docKey, editor, value]);

  const headings = useMemo(
    () => (enableToc ? extractHeadings(sourceMode ? sourceDraft : value) : []),
    [enableToc, sourceDraft, sourceMode, value],
  );

  const toggleSourceMode = () => {
    if (!editor) {
      return;
    }
    if (sourceMode) {
      lastEmittedRef.current = sourceDraft;
      editor.commands.setContent(sourceDraft, { contentType: "markdown", emitUpdate: false });
      setSourceMode(false);
    } else {
      if (serializeTimerRef.current !== null) {
        window.clearTimeout(serializeTimerRef.current);
        serializeTimerRef.current = null;
      }
      pendingSerializeRef.current = false;
      const md = editor.getMarkdown();
      setSourceDraft(md);
      lastEmittedRef.current = md;
      onChangeRef.current(md);
      setSourceMode(true);
    }
  };

  const handleSourceChange = (next: string) => {
    setSourceDraft(next);
    lastEmittedRef.current = next;
    onChangeRef.current(next);
  };

  const scrollToHeading = (heading: TocHeading) => {
    if (sourceMode) {
      toggleSourceMode();
      window.requestAnimationFrame(() => {
        const el = contentContainerRef.current?.querySelectorAll("h1, h2, h3")[heading.index];
        el?.scrollIntoView({ behavior: "smooth", block: "start" });
      });
      return;
    }
    const el = contentContainerRef.current?.querySelectorAll("h1, h2, h3")[heading.index];
    el?.scrollIntoView({ behavior: "smooth", block: "start" });
  };

  const handleFileSelect = async (file: File | undefined) => {
    if (!file || !editor) {
      return;
    }
    setUploadError(null);
    try {
      const relPath = await uploadImageFile(file);
      if (sourceMode) {
        const inserted = `${sourceDraft}${sourceDraft.endsWith("\n") || sourceDraft === "" ? "" : "\n"}![${file.name}](${relPath})\n`;
        handleSourceChange(inserted);
      } else {
        editor.chain().focus().setImage({ src: relPath, alt: file.name }).run();
      }
    } catch (err: unknown) {
      setUploadError(toIpcError(err).message);
    }
  };

  if (!editor) {
    return (
      <div className={cn("rounded-lg border bg-card px-3 py-2 text-xs text-muted-foreground", className)}>
        编辑器加载中…
      </div>
    );
  }

  return (
    <div className={cn("flex flex-col overflow-hidden rounded-lg border bg-card", className)}>
      <div className="flex flex-wrap items-center gap-0.5 border-b bg-muted/40 px-1.5 py-1">
        {!sourceMode && (
          <>
            <ToolbarBtn
              label="二级标题"
              active={editor.isActive("heading", { level: 2 })}
              onClick={() => editor.chain().focus().toggleHeading({ level: 2 }).run()}
            >
              <Heading2 className="size-3.5" />
            </ToolbarBtn>
            <ToolbarBtn
              label="三级标题"
              active={editor.isActive("heading", { level: 3 })}
              onClick={() => editor.chain().focus().toggleHeading({ level: 3 }).run()}
            >
              <Heading3 className="size-3.5" />
            </ToolbarBtn>
            <ToolbarBtn
              label="加粗"
              active={editor.isActive("bold")}
              onClick={() => editor.chain().focus().toggleBold().run()}
            >
              <Bold className="size-3.5" />
            </ToolbarBtn>
            <ToolbarBtn
              label="斜体"
              active={editor.isActive("italic")}
              onClick={() => editor.chain().focus().toggleItalic().run()}
            >
              <Italic className="size-3.5" />
            </ToolbarBtn>
            <ToolbarBtn
              label="行内代码"
              active={editor.isActive("code")}
              onClick={() => editor.chain().focus().toggleCode().run()}
            >
              <Code className="size-3.5" />
            </ToolbarBtn>
            <ToolbarBtn
              label="代码块"
              active={editor.isActive("codeBlock")}
              onClick={() => editor.chain().focus().toggleCodeBlock().run()}
            >
              <FileCode2 className="size-3.5" />
            </ToolbarBtn>
            <ToolbarBtn
              label="无序列表"
              active={editor.isActive("bulletList")}
              onClick={() => editor.chain().focus().toggleBulletList().run()}
            >
              <List className="size-3.5" />
            </ToolbarBtn>
            <ToolbarBtn
              label="有序列表"
              active={editor.isActive("orderedList")}
              onClick={() => editor.chain().focus().toggleOrderedList().run()}
            >
              <ListOrdered className="size-3.5" />
            </ToolbarBtn>
            <ToolbarBtn
              label="引用"
              active={editor.isActive("blockquote")}
              onClick={() => editor.chain().focus().toggleBlockquote().run()}
            >
              <Quote className="size-3.5" />
            </ToolbarBtn>
            <ToolbarBtn
              label="插入表格"
              active={editor.isActive("table")}
              onClick={() =>
                editor.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()
              }
            >
              <Table2 className="size-3.5" />
            </ToolbarBtn>
          </>
        )}
        <ToolbarBtn
          label="插入图片"
          active={false}
          onClick={() => fileInputRef.current?.click()}
        >
          <ImagePlus className="size-3.5" />
        </ToolbarBtn>
        <div className="ml-auto flex items-center gap-0.5">
          {enableToc && (
            <ToolbarBtn
              label="长文目录"
              active={tocOpen}
              onClick={() => setTocOpen((prev) => !prev)}
            >
              <ListTree className="size-3.5" />
            </ToolbarBtn>
          )}
          <Button
            type="button"
            variant={sourceMode ? "secondary" : "ghost"}
            size="xs"
            className="h-6 gap-1 px-2 text-[11px]"
            onClick={toggleSourceMode}
          >
            {sourceMode ? <Eye className="size-3" /> : <Code2 className="size-3" />}
            {sourceMode ? "可视化" : "源码"}
          </Button>
        </div>
        <input
          ref={fileInputRef}
          type="file"
          accept="image/png,image/jpeg,image/webp,image/gif"
          className="hidden"
          onChange={(event) => {
            const file = event.target.files?.[0];
            event.target.value = "";
            void handleFileSelect(file);
          }}
        />
      </div>
      {uploadError !== null && (
        <p role="alert" className="border-b bg-destructive/10 px-3 py-1 text-xs text-destructive">
          图片保存失败：{uploadError}
        </p>
      )}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div ref={contentContainerRef} className="min-w-0 flex-1 overflow-y-auto">
          {sourceMode ? (
            <textarea
              aria-label="Markdown 源码"
              value={sourceDraft}
              onChange={(event) => handleSourceChange(event.target.value)}
              placeholder={placeholder}
              className={cn(
                "w-full resize-none bg-transparent font-mono text-xs leading-relaxed outline-none",
                compact ? "min-h-24 px-3 py-2" : "min-h-64 flex-1 px-4 py-3",
              )}
              rows={compact ? 6 : 18}
            />
          ) : (
            <EditorContent editor={editor} className="flex-1" />
          )}
        </div>
        {enableToc && tocOpen && (
          <aside
            aria-label="长文目录"
            className="w-48 shrink-0 overflow-y-auto border-l bg-muted/20 p-2.5 text-xs"
          >
            <p className="mb-1.5 font-medium text-muted-foreground">目录</p>
            {headings.length === 0 ? (
              <p className="text-[11px] text-muted-foreground">暂无 H1–H3 标题</p>
            ) : (
              <ul className="flex flex-col gap-1">
                {headings.map((h) => (
                  <li key={`${h.index}:${h.text}`}>
                    <button
                      type="button"
                      onClick={() => scrollToHeading(h)}
                      className={cn(
                        "w-full truncate rounded px-1.5 py-0.5 text-left text-muted-foreground hover:bg-accent hover:text-foreground",
                        h.level === 2 && "pl-3",
                        h.level === 3 && "pl-5 text-[11px]",
                      )}
                      title={h.text}
                    >
                      {h.text}
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </aside>
        )}
      </div>
    </div>
  );
}

function ToolbarBtn({
  label,
  active,
  onClick,
  children,
}: {
  label: string;
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <Button
      type="button"
      variant={active ? "secondary" : "ghost"}
      size="icon-xs"
      title={label}
      aria-label={label}
      onClick={onClick}
    >
      {children}
    </Button>
  );
}
