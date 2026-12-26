import { useEffect, useRef, useState } from "react";
import CodeBlockLowlight from "@tiptap/extension-code-block-lowlight";
import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import { Markdown } from "@tiptap/markdown";
import { EditorContent, useEditor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import { common, createLowlight } from "lowlight";
import {
  Bold,
  Code,
  FileCode2,
  Heading2,
  Heading3,
  ImagePlus,
  Italic,
  List,
  ListOrdered,
  Quote,
  Table2,
} from "lucide-react";
import { commands } from "@/bindings";
import { Button } from "@/components/ui/button";
import { callIpc, toIpcError } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { RelativeImage } from "./relative-image";

const lowlight = createLowlight(common);

const ALLOWED_IMAGE_MIMES = new Map<string, string>([
  ["image/png", "png"],
  ["image/jpeg", "jpg"],
  ["image/webp", "webp"],
  ["image/gif", "gif"],
]);

async function uploadImageFile(file: File): Promise<string> {
  const ext = ALLOWED_IMAGE_MIMES.get(file.type) ?? null;
  const buffer = await file.arrayBuffer();
  const bytes = Array.from(new Uint8Array(buffer));
  return callIpc(() => commands.saveImageAsset(bytes, ext));
}

interface MarkdownEditorProps {
  /** 实体唯一标识：变更时强制重置编辑器文档并同步最新 Markdown。 */
  docKey: string;
  value: string;
  onChange: (markdown: string) => void;
  placeholder?: string;
  compact?: boolean;
  className?: string;
}

/**
 * 纯净 GFM Markdown 单一真源编辑器（Tiptap v3 + `@tiptap/markdown`）。
 * 支持标题/列表/引用/表格/代码高亮、剪贴板粘贴截图与相对路径图片 NodeView。
 */
export function MarkdownEditor({
  docKey,
  value,
  onChange,
  placeholder = "支持 Markdown 语法、代码块与直接粘贴截图…",
  compact = false,
  className,
}: MarkdownEditorProps) {
  const onChangeRef = useRef(onChange);
  const lastEmittedRef = useRef<string>(value);
  const lastDocKeyRef = useRef<string>(docKey);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [uploadError, setUploadError] = useState<string | null>(null);

  useEffect(() => {
    onChangeRef.current = onChange;
  }, [onChange]);

  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        codeBlock: false,
      }),
      CodeBlockLowlight.configure({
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
        void (async () => {
          setUploadError(null);
          for (const file of imageFiles) {
            try {
              const relPath = await uploadImageFile(file);
              const { schema } = view.state;
              const imageType = schema.nodes.image;
              if (imageType) {
                const node = imageType.create({ src: relPath, alt: file.name || "截图" });
                view.dispatch(view.state.tr.replaceSelectionWith(node));
              }
            } catch (err: unknown) {
              setUploadError(toIpcError(err).message);
            }
          }
        })();
        return true;
      },
    },
    onUpdate: ({ editor: activeEditor }) => {
      const md = activeEditor.getMarkdown();
      lastEmittedRef.current = md;
      onChangeRef.current(md);
    },
  });

  // 切换文档或外部值显著更新时重新灌入 Markdown（避免回声循环破坏光标）
  useEffect(() => {
    if (!editor) {
      return;
    }
    if (lastDocKeyRef.current !== docKey) {
      lastDocKeyRef.current = docKey;
      lastEmittedRef.current = value;
      editor.commands.setContent(value, { contentType: "markdown", emitUpdate: false });
      return;
    }
    if (value !== lastEmittedRef.current) {
      lastEmittedRef.current = value;
      editor.commands.setContent(value, { contentType: "markdown", emitUpdate: false });
    }
  }, [docKey, editor, value]);

  const handleFileSelect = async (file: File | undefined) => {
    if (!file || !editor) {
      return;
    }
    setUploadError(null);
    try {
      const relPath = await uploadImageFile(file);
      editor.chain().focus().setImage({ src: relPath, alt: file.name }).run();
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
          onClick={() => editor.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()}
        >
          <Table2 className="size-3.5" />
        </ToolbarBtn>
        <ToolbarBtn
          label="插入图片"
          active={false}
          onClick={() => fileInputRef.current?.click()}
        >
          <ImagePlus className="size-3.5" />
        </ToolbarBtn>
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
      <EditorContent editor={editor} className="flex-1 overflow-y-auto" />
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
