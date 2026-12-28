/**
 * react-query 缓存键的唯一来源。
 * 读取（useQuery）与失效（invalidateQueries）必须引用同一份键，避免拼写漂移。
 */
export const queryKeys = {
  projects: {
    all: ["projects"] as const,
    list: () => ["projects", "list"] as const,
    cards: (filter: unknown) => ["projects", "cards", filter] as const,
    detail: (id: string) => ["projects", "detail", id] as const,
  },
  skills: {
    all: ["skills"] as const,
    list: () => ["skills", "list"] as const,
    evidence: (id: string) => ["skills", "evidence", id] as const,
    match: (query: string) => ["skills", "match", query] as const,
  },
  pitfalls: {
    all: ["pitfalls"] as const,
    list: (filter: unknown) => ["pitfalls", "list", filter] as const,
    detail: (id: string) => ["pitfalls", "detail", id] as const,
  },
  decisions: {
    all: ["decisions"] as const,
    project: (projectId: string) => ["decisions", "project", projectId] as const,
  },
  harvests: {
    all: ["harvests"] as const,
    project: (projectId: string, kind?: string) => ["harvests", "project", projectId, kind ?? "all"] as const,
  },
  interviews: {
    all: ["interviews"] as const,
    list: (filter: unknown) => ["interviews", "list", filter] as const,
    detail: (id: string) => ["interviews", "detail", id] as const,
  },
  kb: {
    all: ["kb"] as const,
    folders: () => ["kb", "folders"] as const,
    notes: (filter: unknown) => ["kb", "notes", filter] as const,
    detail: (id: string) => ["kb", "detail", id] as const,
  },
  prompts: {
    all: ["prompts"] as const,
    categories: () => ["prompts", "categories"] as const,
    list: (filter: unknown) => ["prompts", "list", filter] as const,
    detail: (id: string) => ["prompts", "detail", id] as const,
    tags: () => ["prompts", "tags"] as const,
  },
  links: {
    all: ["links"] as const,
    referenced: (sourceType: string, sourceId: string) =>
      ["links", "referenced", sourceType, sourceId] as const,
    backlinks: (noteId: string) => ["links", "backlinks", noteId] as const,
    derivedFromPitfall: (pitfallId: string) => ["links", "derived", pitfallId] as const,
  },
  search: {
    query: (q: string) => ["search", q] as const,
  },
  backups: {
    all: ["backups"] as const,
    warnings: ["backups", "warnings"] as const,
    dataDir: ["backups", "data-dir"] as const,
  },
  assets: {
    orphans: ["assets", "orphans"] as const,
  },
};
