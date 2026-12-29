import type { ReadingStatus } from "@/bindings";

export type ReadingFontSize = "sm" | "md" | "lg";

const FONT_SIZE_KEY = "atlas.reading.fontSize";
const LIST_SCROLL_KEY = "atlas.reading.listScrollTop";

export const READING_STATUS_OPTIONS: ReadonlyArray<{ value: ReadingStatus; label: string }> = [
  { value: "unread", label: "未读" },
  { value: "reading", label: "在读" },
  { value: "read", label: "已读" },
  { value: "revisit", label: "待重读" },
];

export const READING_STATUS_LABELS: Record<ReadingStatus, string> = {
  unread: "未读",
  reading: "在读",
  read: "已读",
  revisit: "待重读",
};

export function loadReadingFontSize(): ReadingFontSize {
  try {
    const raw = localStorage.getItem(FONT_SIZE_KEY);
    if (raw === "sm" || raw === "md" || raw === "lg") {
      return raw;
    }
  } catch {
    return "md";
  }
  return "md";
}

export function saveReadingFontSize(size: ReadingFontSize): void {
  try {
    localStorage.setItem(FONT_SIZE_KEY, size);
  } catch {
    // 隐私模式或存储配额受限时忽略偏好持久化
  }
}

export function loadReadingListScroll(): number {
  try {
    const raw = sessionStorage.getItem(LIST_SCROLL_KEY);
    const parsed = raw ? Number(raw) : 0;
    return Number.isFinite(parsed) && parsed > 0 ? parsed : 0;
  } catch {
    return 0;
  }
}

export function saveReadingListScroll(scrollTop: number): void {
  try {
    sessionStorage.setItem(LIST_SCROLL_KEY, String(Math.max(0, Math.round(scrollTop))));
  } catch {
    // 忽略会话存储异常
  }
}

export function formatReadingDate(iso: string): string {
  if (!iso) {
    return "";
  }
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso.slice(0, 10);
  }
  return date.toLocaleDateString("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  });
}

export function normalizeWhitespace(text: string): string {
  return text.replace(/\s+/g, "");
}
