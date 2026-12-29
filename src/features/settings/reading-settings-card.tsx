import { useEffect, useState } from "react";
import { BookOpenCheck } from "lucide-react";
import type { ReadingDepth } from "@/bindings";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { useReadingPreferences, useSaveReadingPreferences } from "@/features/reading/ai-api";
import { toIpcError } from "@/lib/ipc";

export function ReadingSettingsCard() {
  const prefs = useReadingPreferences();
  const save = useSaveReadingPreferences();

  const [displayName, setDisplayName] = useState("");
  const [project, setProject] = useState("");
  const [goal, setGoal] = useState("");
  const [focus, setFocus] = useState("");
  const [knowledge, setKnowledge] = useState("");
  const [background, setBackground] = useState("");
  const [interestsText, setInterestsText] = useState("");
  const [depth, setDepth] = useState<ReadingDepth>("practical");
  const [importConc, setImportConc] = useState("2");
  const [analysisConc, setAnalysisConc] = useState("2");
  const [timeoutSecs, setTimeoutSecs] = useState("180");
  const [maxChars, setMaxChars] = useState("80000");
  const [maxImages, setMaxImages] = useState("20");
  const [chatInputChars, setChatInputChars] = useState("24000");
  const [chatOutputTokens, setChatOutputTokens] = useState("16384");
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const p = prefs.data;
    if (!p) {
      return;
    }
    setDisplayName(p.display_name);
    setProject(p.project);
    setGoal(p.goal);
    setFocus(p.focus);
    setKnowledge(p.knowledge);
    setBackground(p.background);
    setInterestsText(p.interests.join(", "));
    setDepth(p.depth);
    setImportConc(String(p.max_import_concurrency));
    setAnalysisConc(String(p.max_analysis_concurrency));
    setTimeoutSecs(String(p.request_timeout_secs));
    setMaxChars(String(p.max_article_chars));
    setMaxImages(String(p.max_images));
    setChatInputChars(String(p.max_chat_input_chars));
    setChatOutputTokens(String(p.max_chat_output_tokens));
  }, [prefs.data]);

  const handleSave = async () => {
    setError(null);
    setNotice(null);
    const interests = interestsText
      .split(/[,，\n]/)
      .map((s) => s.trim())
      .filter(Boolean);
    const parseIntOrNull = (s: string) => {
      const n = Number.parseInt(s, 10);
      return Number.isFinite(n) ? n : null;
    };
    try {
      await save.mutateAsync({
        display_name: displayName,
        project,
        goal,
        focus,
        knowledge,
        background,
        interests,
        depth,
        max_import_concurrency: parseIntOrNull(importConc),
        max_analysis_concurrency: parseIntOrNull(analysisConc),
        request_timeout_secs: parseIntOrNull(timeoutSecs),
        max_article_chars: parseIntOrNull(maxChars),
        max_images: parseIntOrNull(maxImages),
        max_chat_input_chars: parseIntOrNull(chatInputChars),
        max_chat_output_tokens: parseIntOrNull(chatOutputTokens),
      });
      setNotice("阅读背景与运行参数已保存");
    } catch (err) {
      setError(toIpcError(err).message);
    }
  };

  return (
    <section className="space-y-4 rounded-xl border bg-card p-5">
      <div className="flex items-center gap-2">
        <BookOpenCheck className="size-4 text-muted-foreground" />
        <h2 className="text-sm font-semibold">阅读背景与运行参数</h2>
      </div>

      <div className="grid gap-3 sm:grid-cols-2">
        <div className="space-y-1.5">
          <Label className="text-xs">称呼</Label>
          <Input value={displayName} onChange={(e) => setDisplayName(e.target.value)} placeholder="可选" />
        </div>
        <div className="space-y-1.5">
          <Label className="text-xs">讲解方式</Label>
          <Select value={depth} onValueChange={(v) => setDepth(v as ReadingDepth)}>
            <SelectTrigger className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="beginner">基础入门</SelectItem>
              <SelectItem value="practical">实践落地</SelectItem>
              <SelectItem value="advanced">深入原理</SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div className="space-y-1.5">
          <Label className="text-xs">当前项目</Label>
          <Input value={project} onChange={(e) => setProject(e.target.value)} placeholder="正在推进的项目" />
        </div>
        <div className="space-y-1.5">
          <Label className="text-xs">关注方法</Label>
          <Input value={focus} onChange={(e) => setFocus(e.target.value)} placeholder="优先关注的方法与思路" />
        </div>
      </div>

      <div className="space-y-1.5">
        <Label className="text-xs">阅读目标</Label>
        <Textarea value={goal} onChange={(e) => setGoal(e.target.value)} rows={2} placeholder="希望通过阅读解决什么问题" />
      </div>

      <div className="grid gap-3 sm:grid-cols-2">
        <div className="space-y-1.5">
          <Label className="text-xs">已有知识</Label>
          <Textarea value={knowledge} onChange={(e) => setKnowledge(e.target.value)} rows={2} placeholder="已掌握并确认的内容" />
        </div>
        <div className="space-y-1.5">
          <Label className="text-xs">背景说明</Label>
          <Textarea value={background} onChange={(e) => setBackground(e.target.value)} rows={2} placeholder="补充背景" />
        </div>
      </div>

      <div className="space-y-1.5">
        <Label className="text-xs">关注主题</Label>
        <Input value={interestsText} onChange={(e) => setInterestsText(e.target.value)} placeholder="用逗号分隔" />
      </div>

      <div className="grid grid-cols-2 gap-3 pt-2 sm:grid-cols-4">
        <div className="space-y-1">
          <Label className="text-xs">导入并发</Label>
          <Input type="number" min={1} max={16} value={importConc} onChange={(e) => setImportConc(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label className="text-xs">分析并发</Label>
          <Input type="number" min={1} max={16} value={analysisConc} onChange={(e) => setAnalysisConc(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label className="text-xs">请求超时秒</Label>
          <Input type="number" min={15} max={600} value={timeoutSecs} onChange={(e) => setTimeoutSecs(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label className="text-xs">单篇图片上限</Label>
          <Input type="number" min={1} max={40} value={maxImages} onChange={(e) => setMaxImages(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label className="text-xs">正文字符上限</Label>
          <Input type="number" min={4000} max={500000} value={maxChars} onChange={(e) => setMaxChars(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label className="text-xs">问答输入字符</Label>
          <Input type="number" min={4000} max={120000} value={chatInputChars} onChange={(e) => setChatInputChars(e.target.value)} />
        </div>
        <div className="space-y-1">
          <Label className="text-xs">问答输出上限</Label>
          <Input type="number" min={1024} max={65536} value={chatOutputTokens} onChange={(e) => setChatOutputTokens(e.target.value)} />
        </div>
      </div>

      {error && <p className="text-xs text-destructive">{error}</p>}
      {notice && <p className="text-xs text-muted-foreground">{notice}</p>}
      <div className="flex justify-end">
        <Button type="button" size="sm" disabled={save.isPending} onClick={() => void handleSave()}>
          {save.isPending ? "保存中…" : "保存阅读设置"}
        </Button>
      </div>
    </section>
  );
}
