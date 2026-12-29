import type {
  DecisionStatus,
  EntityType,
  HarvestKind,
  MasteryStatus,
  PitfallSeverity,
  PitfallStatus,
  SkillCategory,
  SkillProficiency,
} from "@/bindings";

export const SKILL_CATEGORY_LABELS: Record<SkillCategory, string> = {
  frontend: "前端",
  backend: "后端",
  database: "数据库",
  infra: "基础设施",
  ai: "AI / LLM",
  desktop: "桌面端",
  tool: "工具链",
  other: "其他",
};

export const SKILL_CATEGORY_ORDER: SkillCategory[] = [
  "frontend",
  "backend",
  "database",
  "infra",
  "desktop",
  "ai",
  "tool",
  "other",
];

export const SKILL_PROFICIENCY_LABELS: Record<SkillProficiency, string> = {
  wishlist: "想学",
  learning: "学习中",
  practicing: "实战中",
  proficient: "熟练",
};

export const PITFALL_STATUS_LABELS: Record<PitfallStatus, string> = {
  open: "待定位",
  workaround: "已绕过",
  solved: "已解决",
};

export const PITFALL_SEVERITY_LABELS: Record<PitfallSeverity, string> = {
  low: "低",
  medium: "中",
  high: "高",
};

export const DECISION_STATUS_LABELS: Record<DecisionStatus, string> = {
  proposed: "提议中",
  accepted: "已采纳",
  superseded: "已替代",
};

export const HARVEST_KIND_LABELS: Record<HarvestKind, string> = {
  star: "STAR 亮点",
  milestone: "里程碑",
  reflection: "通用复盘",
};

export const ENTITY_TYPE_LABELS: Record<EntityType, string> = {
  project: "项目",
  pitfall: "踩坑",
  decision: "架构决策",
  harvest: "项目亮点",
  skill: "技术栈",
  interview_question: "面试题",
  note: "知识笔记",
  prompt: "提示词",
  article: "文章",
  topic: "学习专题",
  job_application: "求职投递",
};

export const MASTERY_STATUS_LABELS: Record<MasteryStatus, string> = {
  todo: "待准备",
  review: "需要复习",
  mastered: "已掌握",
};

/** 简洁统一的原生下拉框样式，适配亮/暗双主题与键盘导航。 */
export const SELECT_CLASS =
  "h-8 rounded-md border border-input bg-background px-2.5 text-xs text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/50";

export function formatBytes(bytes: number): string {
  if (bytes < 1024) {
    return `${Math.round(bytes)} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function formatShortDate(iso: string): string {
  return iso.length >= 10 ? iso.slice(0, 10) : iso;
}
