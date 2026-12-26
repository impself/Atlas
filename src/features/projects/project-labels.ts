import type { ProjectKind, ProjectStatus } from "@/bindings";

/**
 * 用 `Record<枚举, string>` 而不是普通对象：
 * 后端将来新增一个状态而这里没有补标签时，类型检查会直接报错，而不是在界面上留下空白。
 */
export const PROJECT_STATUS_LABELS: Record<ProjectStatus, string> = {
  idea: "想法",
  active: "进行中",
  shipped: "已交付",
  maintenance: "维护中",
  archived: "已归档",
};

export const PROJECT_KIND_LABELS: Record<ProjectKind, string> = {
  personal: "个人",
  work: "工作",
  opensource: "开源",
  learning: "学习",
};
