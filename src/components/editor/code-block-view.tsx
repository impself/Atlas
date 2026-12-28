import { useState } from "react";
import { NodeViewContent, NodeViewWrapper, type NodeViewProps } from "@tiptap/react";
import { Check, Copy } from "lucide-react";
import { Button } from "@/components/ui/button";

const CODE_LANGUAGES = [
  { value: "", label: "纯文本" },
  { value: "typescript", label: "TypeScript" },
  { value: "javascript", label: "JavaScript" },
  { value: "rust", label: "Rust" },
  { value: "go", label: "Go" },
  { value: "python", label: "Python" },
  { value: "java", label: "Java" },
  { value: "c", label: "C" },
  { value: "cpp", label: "C++" },
  { value: "sql", label: "SQL" },
  { value: "bash", label: "Bash / Shell" },
  { value: "json", label: "JSON" },
  { value: "yaml", label: "YAML" },
  { value: "toml", label: "TOML" },
  { value: "html", label: "HTML" },
  { value: "css", label: "CSS" },
  { value: "markdown", label: "Markdown" },
  { value: "mermaid", label: "Mermaid（原文）" },
] as const;

/**
 * 代码块 NodeView（B2.1）：支持语言选择与一键复制代码。
 * 保留 `mermaid` 原文围栏与语言标识，不引入第三方渲染依赖。
 */
export function CodeBlockView({ node, updateAttributes }: NodeViewProps) {
  const [copied, setCopied] = useState(false);
  const language = typeof node.attrs.language === "string" ? node.attrs.language : "";
  const isCustomLang =
    language !== "" && !CODE_LANGUAGES.some((item) => item.value === language);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(node.textContent);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(false);
    }
  };

  return (
    <NodeViewWrapper className="atlas-code-block relative my-3 overflow-hidden rounded-lg border bg-muted/40">
      <div
        contentEditable={false}
        className="flex items-center justify-between gap-2 border-b bg-muted/60 px-2.5 py-1"
      >
        <select
          aria-label="代码块语言"
          value={language}
          onChange={(event) => updateAttributes({ language: event.target.value || null })}
          className="h-6 rounded border border-input bg-background px-1.5 text-[11px] text-foreground outline-none focus-visible:border-ring"
        >
          {CODE_LANGUAGES.map((item) => (
            <option key={item.value || "plain"} value={item.value}>
              {item.label}
            </option>
          ))}
          {isCustomLang && <option value={language}>{language}</option>}
        </select>
        <div className="flex items-center gap-2">
          {language === "mermaid" && (
            <span className="text-[10px] text-muted-foreground">保留图表源码</span>
          )}
          <Button
            type="button"
            variant="ghost"
            size="xs"
            className="h-6 gap-1 px-2 text-[11px]"
            onClick={() => void handleCopy()}
          >
            {copied ? <Check className="size-3 text-emerald-600" /> : <Copy className="size-3" />}
            {copied ? "已复制" : "复制代码"}
          </Button>
        </div>
      </div>
      <pre className="m-0 overflow-x-auto bg-transparent p-3 text-xs leading-relaxed">
        <code>
          <NodeViewContent />
        </code>
      </pre>
    </NodeViewWrapper>
  );
}
