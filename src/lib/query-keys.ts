/**
 * react-query 缓存键的唯一来源。
 * 读取（useQuery）与失效（invalidateQueries）必须引用同一份键，
 * 集中定义是为了避免各处手写字符串时拼写漂移，导致"改了数据但列表不刷新"。
 */
export const queryKeys = {
  projects: {
    all: ["projects"] as const,
  },
};
