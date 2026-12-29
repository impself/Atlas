//! 阶段 E2：导入与模型任务统一管理器。
//! - 独立信号量：`imports`（默认 2，1–16）与 `analyses`（默认 2，1–16）；
//! - 互斥规则：`profile` 全局互斥、同 `topic` 互斥、同 `source_url` 导入互斥、同 `article` `chat` 互斥、同 `article` 非 `chat`/`novelty` 互斥；
//! - `StreamBatcher` 按 120ms 或 4 KiB 合并思考增量并在任务结束时发送清空标志；
//! - 保留最近 64 条已完成任务，支持单任务取消与退出全部取消。

use std::{
    collections::HashMap,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use uuid::Uuid;

use crate::domain::{
    error::{AppError, AppResult},
    now_utc_rfc3339,
    reading_ai::{TaskSnapshot, TaskState, TaskStreamEvent},
};

const MAX_FINISHED_TASKS: usize = 64;
const STREAM_FLUSH_BYTES: usize = 4096;
const STREAM_FLUSH_INTERVAL: Duration = Duration::from_millis(120);

pub type TaskEventSink = Arc<dyn Fn(&TaskSnapshot) + Send + Sync>;
pub type StreamEventSink = Arc<dyn Fn(&TaskStreamEvent) + Send + Sync>;

#[derive(Debug, Clone)]
pub struct TaskSpec {
    pub id: Option<String>,
    pub kind: String,
    pub article_id: Option<String>,
    pub topic_id: Option<String>,
    pub source_url: String,
    pub title: String,
}

struct TaskEntry {
    snapshot: TaskSnapshot,
    cancel: Arc<AtomicBool>,
    article_claim: Option<String>,
    chat_article_claim: Option<String>,
    topic_claim: Option<String>,
    url_claim: Option<String>,
    profile_claim: bool,
    seq: u64,
}

#[derive(Default)]
struct InnerState {
    next_seq: u64,
    tasks: HashMap<String, TaskEntry>,
    active_imports: usize,
    active_analyses: usize,
    max_imports: usize,
    max_analyses: usize,
    shutting_down: bool,
}

#[derive(Clone)]
pub struct TaskManager {
    state: Arc<(Mutex<InnerState>, Condvar)>,
    on_task: Arc<Mutex<Option<TaskEventSink>>>,
    on_stream: Arc<Mutex<Option<StreamEventSink>>>,
}

impl Default for TaskManager {
    fn default() -> Self {
        Self::new(2, 2)
    }
}

impl TaskManager {
    pub fn new(max_imports: usize, max_analyses: usize) -> Self {
        Self {
            state: Arc::new((
                Mutex::new(InnerState {
                    max_imports: max_imports.clamp(1, 16),
                    max_analyses: max_analyses.clamp(1, 16),
                    ..InnerState::default()
                }),
                Condvar::new(),
            )),
            on_task: Arc::new(Mutex::new(None)),
            on_stream: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_sinks(&self, on_task: TaskEventSink, on_stream: StreamEventSink) {
        if let Ok(mut guard) = self.on_task.lock() {
            *guard = Some(on_task);
        }
        if let Ok(mut guard) = self.on_stream.lock() {
            *guard = Some(on_stream);
        }
    }

    pub fn update_limits(&self, max_imports: usize, max_analyses: usize) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut st) = lock.lock() {
            st.max_imports = max_imports.clamp(1, 16);
            st.max_analyses = max_analyses.clamp(1, 16);
            cvar.notify_all();
        }
    }

    pub fn list(&self) -> Vec<TaskSnapshot> {
        let (lock, _) = &*self.state;
        let Ok(st) = lock.lock() else {
            return Vec::new();
        };
        let mut items: Vec<(u64, TaskSnapshot)> = st
            .tasks
            .values()
            .map(|e| (e.seq, e.snapshot.clone()))
            .collect();
        items.sort_by_key(|b| std::cmp::Reverse(b.0));
        items.into_iter().map(|(_, s)| s).collect()
    }

    pub fn has_active_article_task(&self, article_id: &str) -> bool {
        let (lock, _) = &*self.state;
        let Ok(st) = lock.lock() else {
            return false;
        };
        st.tasks.values().any(|e| {
            e.article_claim.as_deref() == Some(article_id) && !e.snapshot.state.is_finished()
        })
    }

    pub fn cancel(&self, task_id: &str) -> AppResult<bool> {
        let (lock, cvar) = &*self.state;
        let emit_snap = {
            let mut st = lock
                .lock()
                .map_err(|_| AppError::Internal("任务状态锁异常".into()))?;
            let Some(entry) = st.tasks.get_mut(task_id) else {
                return Ok(false);
            };
            if entry.snapshot.state.is_finished() {
                return Ok(false);
            }
            entry.cancel.store(true, Ordering::Relaxed);
            if entry.snapshot.state == TaskState::Queued {
                entry.snapshot.state = TaskState::Cancelled;
                entry.snapshot.stage = "cancelled".into();
                entry.snapshot.message = "已取消".into();
                entry.snapshot.updated_at = now_utc_rfc3339();
            } else {
                entry.snapshot.message = "正在取消…".into();
                entry.snapshot.updated_at = now_utc_rfc3339();
            }
            let snap = entry.snapshot.clone();
            cvar.notify_all();
            snap
        };
        self.emit_task(&emit_snap);
        Ok(true)
    }

    pub fn cancel_all(&self) {
        let (lock, cvar) = &*self.state;
        let snaps = if let Ok(mut st) = lock.lock() {
            st.shutting_down = true;
            let mut out = Vec::new();
            for entry in st.tasks.values_mut() {
                if !entry.snapshot.state.is_finished() {
                    entry.cancel.store(true, Ordering::Relaxed);
                    entry.snapshot.state = TaskState::Cancelled;
                    entry.snapshot.stage = "cancelled".into();
                    entry.snapshot.message = "应用退出已取消".into();
                    entry.snapshot.updated_at = now_utc_rfc3339();
                    out.push(entry.snapshot.clone());
                }
            }
            cvar.notify_all();
            out
        } else {
            Vec::new()
        };
        for snap in snaps {
            self.emit_task(&snap);
        }
    }

    /// 登记任务并校验互斥冲突；成功后在后台线程执行并自动释放信号量与发送清空事件。
    pub fn spawn<F>(&self, spec: TaskSpec, work: F) -> AppResult<TaskSnapshot>
    where
        F: FnOnce(TaskContext) -> AppResult<()> + Send + 'static,
    {
        let id = spec
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| Uuid::now_v7().to_string());
        let is_import = spec.kind == "import";
        let is_chat = spec.kind == "chat";
        let is_novelty = spec.kind == "novelty";
        let is_profile = spec.kind == "profile";

        let article_claim = if !is_chat && !is_novelty {
            spec.article_id.clone()
        } else {
            None
        };
        let chat_article_claim = if is_chat {
            spec.article_id.clone()
        } else {
            None
        };
        let topic_claim = spec.topic_id.clone();
        let url_claim = if is_import && !spec.source_url.is_empty() {
            Some(spec.source_url.clone())
        } else {
            None
        };

        let cancel = Arc::new(AtomicBool::new(false));
        let now = now_utc_rfc3339();
        let snapshot = TaskSnapshot {
            id: id.clone(),
            kind: spec.kind.clone(),
            article_id: spec.article_id.clone(),
            topic_id: spec.topic_id.clone(),
            title: spec.title.clone(),
            source_url: spec.source_url.clone(),
            state: TaskState::Queued,
            stage: "queued".into(),
            message: "排队等待执行".into(),
            error: None,
            created_at: now.clone(),
            updated_at: now,
        };

        {
            let (lock, _) = &*self.state;
            let mut st = lock
                .lock()
                .map_err(|_| AppError::Internal("任务状态锁异常".into()))?;
            if st.shutting_down {
                return Err(AppError::Validation("应用正在退出，无法启动新任务".into()));
            }
            if st.tasks.contains_key(&id) {
                return Err(AppError::Conflict("任务编号已存在".into()));
            }
            for existing in st.tasks.values() {
                if existing.snapshot.state.is_finished() {
                    continue;
                }
                if is_profile && existing.profile_claim {
                    return Err(AppError::Conflict(
                        "正在生成个人画像，请等待完成后重试".into(),
                    ));
                }
                if topic_claim.is_some() && existing.topic_claim == topic_claim {
                    return Err(AppError::Conflict("当前专题有进行中的分析任务".into()));
                }
                if url_claim.is_some() && existing.url_claim == url_claim {
                    return Err(AppError::Conflict("该链接正在导入中".into()));
                }
                if chat_article_claim.is_some() && existing.chat_article_claim == chat_article_claim
                {
                    return Err(AppError::Conflict("当前文章正在生成回答，请稍候".into()));
                }
                if article_claim.is_some() && existing.article_claim == article_claim {
                    return Err(AppError::Conflict(
                        "当前文章有进行中的分析或分类任务".into(),
                    ));
                }
            }
            st.next_seq += 1;
            let seq = st.next_seq;
            st.tasks.insert(
                id.clone(),
                TaskEntry {
                    snapshot: snapshot.clone(),
                    cancel: Arc::clone(&cancel),
                    article_claim,
                    chat_article_claim,
                    topic_claim,
                    url_claim,
                    profile_claim: is_profile,
                    seq,
                },
            );
            prune_finished(&mut st);
        }

        self.emit_task(&snapshot);

        let manager = self.clone();
        let ctx = TaskContext {
            task_id: id.clone(),
            article_id: spec.article_id,
            is_import,
            cancel,
            manager: manager.clone(),
        };

        std::thread::Builder::new()
            .name(format!("atlas-task-{}", &id[..id.len().min(8)]))
            .spawn(move || {
                let permit = match manager.acquire_permit(&ctx.task_id, ctx.is_import, &ctx.cancel)
                {
                    Ok(permit) => permit,
                    Err(err) => {
                        manager.finish(&ctx.task_id, Err(err));
                        return;
                    }
                };
                manager.set_stage(&ctx.task_id, TaskState::Running, "running", "正在处理");
                let result = work(ctx.clone());
                drop(permit);
                manager.emit_stream(&TaskStreamEvent {
                    task_id: ctx.task_id.clone(),
                    article_id: ctx.article_id.clone(),
                    chunk: String::new(),
                    clear: true,
                });
                manager.finish(&ctx.task_id, result);
            })
            .map_err(|err| AppError::Internal(format!("启动任务线程失败: {err}")))?;

        Ok(snapshot)
    }

    fn acquire_permit(
        &self,
        _task_id: &str,
        is_import: bool,
        cancel: &Arc<AtomicBool>,
    ) -> AppResult<PermitGuard> {
        let (lock, cvar) = &*self.state;
        let mut st = lock
            .lock()
            .map_err(|_| AppError::Internal("任务信号量锁异常".into()))?;
        loop {
            if cancel.load(Ordering::Relaxed) || st.shutting_down {
                return Err(AppError::Cancelled("任务已取消".into()));
            }
            let can_enter = if is_import {
                st.active_imports < st.max_imports
            } else {
                st.active_analyses < st.max_analyses
            };
            if can_enter {
                if is_import {
                    st.active_imports += 1;
                } else {
                    st.active_analyses += 1;
                }
                return Ok(PermitGuard {
                    state: Arc::clone(&self.state),
                    is_import,
                });
            }
            let (guard, _) = cvar
                .wait_timeout(st, Duration::from_millis(200))
                .map_err(|_| AppError::Internal("等待任务容量失败".into()))?;
            st = guard;
        }
    }

    fn set_stage(&self, task_id: &str, state: TaskState, stage: &str, message: &str) {
        let (lock, _) = &*self.state;
        let snap = if let Ok(mut st) = lock.lock() {
            if let Some(entry) = st.tasks.get_mut(task_id) {
                if entry.snapshot.state.is_finished() {
                    return;
                }
                entry.snapshot.state = state;
                entry.snapshot.stage = stage.to_owned();
                entry.snapshot.message = message.to_owned();
                entry.snapshot.updated_at = now_utc_rfc3339();
                Some(entry.snapshot.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(s) = snap {
            self.emit_task(&s);
        }
    }

    fn set_meta(&self, task_id: &str, title: Option<String>, source_url: Option<String>) {
        let (lock, _) = &*self.state;
        let snap = if let Ok(mut st) = lock.lock() {
            if let Some(entry) = st.tasks.get_mut(task_id) {
                if let Some(t) = title {
                    entry.snapshot.title = t;
                }
                if let Some(u) = source_url {
                    entry.snapshot.source_url = u;
                }
                entry.snapshot.updated_at = now_utc_rfc3339();
                Some(entry.snapshot.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(s) = snap {
            self.emit_task(&s);
        }
    }

    fn finish(&self, task_id: &str, result: AppResult<()>) {
        let (lock, cvar) = &*self.state;
        let snap = if let Ok(mut st) = lock.lock() {
            let Some(entry) = st.tasks.get_mut(task_id) else {
                return;
            };
            if entry.cancel.load(Ordering::Relaxed) || matches!(result, Err(AppError::Cancelled(_)))
            {
                entry.snapshot.state = TaskState::Cancelled;
                entry.snapshot.stage = "cancelled".into();
                entry.snapshot.message = "已取消".into();
                entry.snapshot.error = None;
            } else {
                match result {
                    Ok(()) => {
                        entry.snapshot.state = TaskState::Completed;
                        entry.snapshot.stage = "completed".into();
                        entry.snapshot.message = "已完成".into();
                        entry.snapshot.error = None;
                    }
                    Err(err) => {
                        entry.snapshot.state = TaskState::Failed;
                        entry.snapshot.stage = "failed".into();
                        entry.snapshot.message = "执行失败".into();
                        entry.snapshot.error = Some(err.to_string());
                    }
                }
            }
            entry.snapshot.updated_at = now_utc_rfc3339();
            let s = entry.snapshot.clone();
            prune_finished(&mut st);
            cvar.notify_all();
            Some(s)
        } else {
            None
        };
        if let Some(s) = snap {
            self.emit_task(&s);
        }
    }

    fn emit_task(&self, snap: &TaskSnapshot) {
        if let Ok(guard) = self.on_task.lock()
            && let Some(sink) = guard.as_ref()
        {
            sink(snap);
        }
    }

    fn emit_stream(&self, evt: &TaskStreamEvent) {
        if let Ok(guard) = self.on_stream.lock()
            && let Some(sink) = guard.as_ref()
        {
            sink(evt);
        }
    }
}

struct PermitGuard {
    state: Arc<(Mutex<InnerState>, Condvar)>,
    is_import: bool,
}

impl Drop for PermitGuard {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut st) = lock.lock() {
            if self.is_import {
                st.active_imports = st.active_imports.saturating_sub(1);
            } else {
                st.active_analyses = st.active_analyses.saturating_sub(1);
            }
            cvar.notify_all();
        }
    }
}

fn prune_finished(st: &mut InnerState) {
    let mut finished: Vec<(u64, String)> = st
        .tasks
        .iter()
        .filter(|(_, e)| e.snapshot.state.is_finished())
        .map(|(id, e)| (e.seq, id.clone()))
        .collect();
    if finished.len() <= MAX_FINISHED_TASKS {
        return;
    }
    finished.sort_by_key(|(seq, _)| *seq);
    let drop_count = finished.len() - MAX_FINISHED_TASKS;
    for (_, id) in finished.into_iter().take(drop_count) {
        st.tasks.remove(&id);
    }
}

#[derive(Clone)]
pub struct TaskContext {
    pub task_id: String,
    pub article_id: Option<String>,
    is_import: bool,
    pub cancel: Arc<AtomicBool>,
    manager: TaskManager,
}

impl TaskContext {
    pub fn stage(&self, state: TaskState, stage: &str, message: &str) {
        self.manager.set_stage(&self.task_id, state, stage, message);
    }

    pub fn set_meta(&self, title: Option<String>, source_url: Option<String>) {
        self.manager.set_meta(&self.task_id, title, source_url);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn batcher(&self) -> StreamBatcher {
        StreamBatcher {
            task_id: self.task_id.clone(),
            article_id: self.article_id.clone(),
            manager: self.manager.clone(),
            buf: String::new(),
            last_flush: Instant::now(),
        }
    }
}

/// 思考增量节流器：按 120ms 或 4 KiB 合并推送，降低前端重渲染频率。
pub struct StreamBatcher {
    task_id: String,
    article_id: Option<String>,
    manager: TaskManager,
    buf: String,
    last_flush: Instant,
}

impl StreamBatcher {
    pub fn push(&mut self, chunk: &str) {
        if chunk.is_empty() {
            return;
        }
        self.buf.push_str(chunk);
        if self.buf.len() >= STREAM_FLUSH_BYTES
            || self.last_flush.elapsed() >= STREAM_FLUSH_INTERVAL
        {
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        if self.buf.is_empty() {
            return;
        }
        let chunk = std::mem::take(&mut self.buf);
        self.last_flush = Instant::now();
        self.manager.emit_stream(&TaskStreamEvent {
            task_id: self.task_id.clone(),
            article_id: self.article_id.clone(),
            chunk,
            clear: false,
        });
    }
}

impl Drop for StreamBatcher {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_article_mutex_and_allows_parallel_chat() {
        let mgr = TaskManager::new(1, 2);
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let gate_bg = Arc::clone(&gate);

        let t1 = mgr
            .spawn(
                TaskSpec {
                    id: None,
                    kind: "analysis".into(),
                    article_id: Some("a1".into()),
                    topic_id: None,
                    source_url: String::new(),
                    title: "分析任务".into(),
                },
                move |_| {
                    let (lock, cv) = &*gate_bg;
                    let mut done = lock.lock().unwrap();
                    while !*done {
                        done = cv.wait(done).unwrap();
                    }
                    Ok(())
                },
            )
            .expect("t1");

        // 同文章第二个 analysis 必须冲突拒绝
        assert!(
            mgr.spawn(
                TaskSpec {
                    id: None,
                    kind: "classify".into(),
                    article_id: Some("a1".into()),
                    topic_id: None,
                    source_url: String::new(),
                    title: "分类".into(),
                },
                |_| Ok(()),
            )
            .is_err()
        );

        // 同文章 chat 允许并发
        let t2 = mgr
            .spawn(
                TaskSpec {
                    id: None,
                    kind: "chat".into(),
                    article_id: Some("a1".into()),
                    topic_id: None,
                    source_url: String::new(),
                    title: "问答".into(),
                },
                |_| Ok(()),
            )
            .expect("chat allowed");

        let (lock, cv) = &*gate;
        *lock.lock().unwrap() = true;
        cv.notify_all();

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let list = mgr.list();
            let done_1 = list
                .iter()
                .any(|t| t.id == t1.id && t.state == TaskState::Completed);
            let done_2 = list
                .iter()
                .any(|t| t.id == t2.id && t.state == TaskState::Completed);
            if done_1 && done_2 {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("tasks did not complete in time");
    }

    #[test]
    fn cancel_during_execution_forces_cancelled_even_if_work_returns_ok() {
        let mgr = TaskManager::new(1, 1);
        let started = Arc::new((Mutex::new(false), Condvar::new()));
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let started_bg = Arc::clone(&started);
        let release_bg = Arc::clone(&release);

        let snap = mgr
            .spawn(
                TaskSpec {
                    id: None,
                    kind: "import".into(),
                    article_id: None,
                    topic_id: None,
                    source_url: "https://example.com/slow".into(),
                    title: "慢导入".into(),
                },
                move |_| {
                    {
                        let (lock, cv) = &*started_bg;
                        *lock.lock().unwrap() = true;
                        cv.notify_all();
                    }
                    let (lock, cv) = &*release_bg;
                    let mut go = lock.lock().unwrap();
                    while !*go {
                        go = cv.wait(go).unwrap();
                    }
                    Ok(())
                },
            )
            .expect("spawn");

        {
            let (lock, cv) = &*started;
            let mut st = lock.lock().unwrap();
            while !*st {
                st = cv.wait(st).unwrap();
            }
        }
        assert!(mgr.cancel(&snap.id).expect("cancel"));
        {
            let (lock, cv) = &*release;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        }

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Some(cur) = mgr.list().into_iter().find(|t| t.id == snap.id)
                && cur.state.is_finished()
            {
                assert_eq!(cur.state, TaskState::Cancelled);
                assert_eq!(cur.error, None);
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("cancelled task did not finish in time");
    }
}
