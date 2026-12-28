import { useEffect, useRef, useState } from "react";
import { Check, Loader2, Sparkles, Wifi } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { toIpcError } from "@/lib/ipc";
import { useAiConfig, useSaveAiConfig, useTestAiConnection } from "./api";

const AI_PRESETS = [
  { label: "DeepSeek", baseUrl: "https://api.deepseek.com/v1", model: "deepseek-chat" },
  { label: "OpenAI", baseUrl: "https://api.openai.com/v1", model: "gpt-4o-mini" },
  { label: "Ollama 本地", baseUrl: "http://localhost:11434/v1", model: "qwen2.5:7b" },
  { label: "SiliconFlow", baseUrl: "https://api.siliconflow.cn/v1", model: "Qwen/Qwen2.5-7B-Instruct" },
] as const;

/** 设置页中的 OpenAI 兼容 AI 配置卡：密钥仅存 `$APPDATA/ai-config.json`，不进数据库与归档。 */
export function AiSettingsCard() {
  const config = useAiConfig();
  const saveConfig = useSaveAiConfig();
  const testConn = useTestAiConnection();

  const [baseUrl, setBaseUrl] = useState("https://api.deepseek.com/v1");
  const [model, setModel] = useState("deepseek-chat");
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [timeoutSecs, setTimeoutSecs] = useState("60");
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const hydratedRef = useRef(false);
  useEffect(() => {
    if (config.data && !hydratedRef.current) {
      hydratedRef.current = true;
      setBaseUrl(config.data.base_url);
      setModel(config.data.model);
      setTimeoutSecs(String(config.data.timeout_secs));
    }
  }, [config.data]);

  const handleSave = async (clearKey = false) => {
    try {
      setError(null);
      setNotice(null);
      const parsedTimeout = Number.parseInt(timeoutSecs, 10);
      await saveConfig.mutateAsync({
        base_url: baseUrl,
        model,
        api_key: clearKey ? null : apiKeyInput.trim() || null,
        clear_api_key: clearKey,
        timeout_secs: Number.isFinite(parsedTimeout) ? parsedTimeout : 60,
      });
      setApiKeyInput("");
      setNotice(clearKey ? "已清空保存的 API Key。" : "AI 配置已保存。");
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  const handleTest = async () => {
    try {
      setError(null);
      setNotice(null);
      const res = await testConn.mutateAsync();
      setNotice(`连接成功（${res.model} · ${res.latency_ms} ms）：${res.reply_preview}`);
    } catch (err: unknown) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <section className="flex flex-col gap-3 rounded-lg border bg-card p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Sparkles className="size-4 text-primary" />
          <h2 className="text-sm font-semibold">AI 助手配置（OpenAI 兼容）</h2>
          {config.data && (
            <Badge variant={config.data.ready ? "default" : "secondary"}>
              {config.data.ready ? "已就绪" : "待填写 Key"}
            </Badge>
          )}
        </div>
        <div className="flex flex-wrap gap-1">
          {AI_PRESETS.map((preset) => (
            <Button
              key={preset.label}
              type="button"
              variant="outline"
              size="xs"
              onClick={() => {
                setBaseUrl(preset.baseUrl);
                setModel(preset.model);
              }}
            >
              {preset.label}
            </Button>
          ))}
        </div>
      </div>

      <p className="text-xs text-muted-foreground">
        支持 DeepSeek、OpenAI、SiliconFlow 及本地 Ollama。API Key 仅保存在本机 <code>ai-config.json</code>（不写入 SQLite 数据库或 .zip 备份），也支持读取环境变量 <code>ATLAS_AI_API_KEY</code> / <code>OPENAI_API_KEY</code>。所有 AI 输出均为草稿，须经你确认后才会写入。
      </p>

      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
        <div className="flex flex-col gap-1 md:col-span-2">
          <Label htmlFor="ai-base-url">Base URL</Label>
          <Input
            id="ai-base-url"
            className="h-8 font-mono text-xs"
            value={baseUrl}
            onChange={(e) => setBaseUrl(e.target.value)}
            placeholder="https://api.deepseek.com/v1"
          />
        </div>
        <div className="flex flex-col gap-1">
          <Label htmlFor="ai-model">模型名称</Label>
          <Input
            id="ai-model"
            className="h-8 font-mono text-xs"
            value={model}
            onChange={(e) => setModel(e.target.value)}
            placeholder="deepseek-chat"
          />
        </div>
        <div className="flex flex-col gap-1 md:col-span-2">
          <Label htmlFor="ai-api-key">
            API Key（留空保持不变
            {config.data?.has_api_key
              ? `，当前：${config.data.api_key_masked}${config.data.key_from_env ? "（来自环境变量）" : ""}`
              : "，本地 Ollama 可留空"}
            ）
          </Label>
          <Input
            id="ai-api-key"
            type="password"
            className="h-8 font-mono text-xs"
            value={apiKeyInput}
            onChange={(e) => setApiKeyInput(e.target.value)}
            placeholder={config.data?.has_api_key ? "输入新 Key 以覆盖…" : "sk-..."}
          />
        </div>
        <div className="flex flex-col gap-1">
          <Label htmlFor="ai-timeout">超时（秒）</Label>
          <Input
            id="ai-timeout"
            type="number"
            min={10}
            max={180}
            className="h-8 text-xs tabular-nums"
            value={timeoutSecs}
            onChange={(e) => setTimeoutSecs(e.target.value)}
          />
        </div>
      </div>

      {notice !== null && (
        <p className="inline-flex items-center gap-1.5 text-xs text-emerald-600 dark:text-emerald-400">
          <Check className="size-3.5 shrink-0" />
          {notice}
        </p>
      )}
      {error !== null && (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      )}

      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" disabled={saveConfig.isPending} onClick={() => void handleSave(false)}>
          {saveConfig.isPending && <Loader2 className="size-3.5 animate-spin" />}
          保存配置
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={testConn.isPending}
          onClick={() => void handleTest()}
        >
          {testConn.isPending ? <Loader2 className="size-3.5 animate-spin" /> : <Wifi className="size-3.5" />}
          测试连接
        </Button>
        {config.data?.has_api_key && !config.data.key_from_env && (
          <Button
            variant="ghost"
            size="sm"
            disabled={saveConfig.isPending}
            onClick={() => void handleSave(true)}
          >
            清空 Key
          </Button>
        )}
      </div>
    </section>
  );
}
