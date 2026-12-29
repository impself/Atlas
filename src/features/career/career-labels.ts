import type { InterviewRoundResult, JobApplicationStatus } from "@/bindings";

export const JOB_STATUS_LABELS: Record<JobApplicationStatus, string> = {
  wishlist: "待投递",
  applied: "已投递",
  assessment: "笔试",
  interview: "面试中",
  pending_offer: "意向池",
  offer: "Offer",
  rejected: "未通过",
  archived: "已归档",
};

export const JOB_STATUS_ORDER: readonly JobApplicationStatus[] = [
  "wishlist",
  "applied",
  "assessment",
  "interview",
  "pending_offer",
  "offer",
  "rejected",
  "archived",
];

/** 看板默认展示的活跃与归档列顺序。 */
export const BOARD_STATUS_COLUMNS: readonly JobApplicationStatus[] = [
  "wishlist",
  "applied",
  "assessment",
  "interview",
  "pending_offer",
  "offer",
  "rejected",
  "archived",
];

/** 计入「流程中」统计胶囊的状态集合。 */
export const IN_PROGRESS_STATUSES: ReadonlySet<JobApplicationStatus> = new Set([
  "applied",
  "assessment",
  "interview",
  "pending_offer",
]);

export const JOB_STATUS_BADGE_CLASSES: Record<JobApplicationStatus, string> = {
  wishlist: "border-border bg-muted/60 text-muted-foreground",
  applied: "border-sky-500/30 bg-sky-500/10 text-sky-700 dark:text-sky-300",
  assessment: "border-violet-500/30 bg-violet-500/10 text-violet-700 dark:text-violet-300",
  interview: "border-amber-500/35 bg-amber-500/12 text-amber-700 dark:text-amber-300",
  pending_offer: "border-cyan-500/30 bg-cyan-500/10 text-cyan-700 dark:text-cyan-300",
  offer: "border-emerald-500/35 bg-emerald-500/12 text-emerald-700 dark:text-emerald-300",
  rejected: "border-rose-500/25 bg-rose-500/10 text-rose-700 dark:text-rose-300",
  archived: "border-border bg-muted/40 text-muted-foreground",
};

export const ROUND_RESULT_LABELS: Record<InterviewRoundResult, string> = {
  pending: "待面试",
  waiting: "等结果",
  passed: "通过",
  failed: "未通过",
};

export const ROUND_RESULT_ORDER: readonly InterviewRoundResult[] = [
  "pending",
  "waiting",
  "passed",
  "failed",
];

export const ROUND_RESULT_CLASSES: Record<InterviewRoundResult, string> = {
  pending: "border-border bg-muted/50 text-muted-foreground",
  waiting: "border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300",
  passed: "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300",
  failed: "border-rose-500/25 bg-rose-500/10 text-rose-700 dark:text-rose-300",
};

export const QUICK_ROUND_PRESETS = ["一面", "二面", "三面", "HR 面"] as const;

export type CareerViewMode = "list" | "board";

const VIEW_MODE_KEY = "atlas.career.view-mode";

export function loadCareerViewMode(): CareerViewMode {
  try {
    const raw = window.localStorage.getItem(VIEW_MODE_KEY);
    if (raw === "board" || raw === "list") {
      return raw;
    }
  } catch {
    // 忽略不可访问的 localStorage
  }
  return "list";
}

export function saveCareerViewMode(mode: CareerViewMode): void {
  try {
    window.localStorage.setItem(VIEW_MODE_KEY, mode);
  } catch {
    // 忽略存储限制
  }
}

export function isSafeExternalUrl(raw: string): boolean {
  const trimmed = raw.trim();
  return trimmed.startsWith("http://") || trimmed.startsWith("https://");
}
