//! 领域事件：services 层每次写操作后派发，为未来的插件与 AI 钩子预留订阅点。
//! v0.1 只做进程内分发；没有任何订阅者时，派发是空操作。

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// 领域事件。只描述"发生了什么"而不携带完整实体，订阅方需要详情时自行读取。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainEvent {
    ProjectCreated { id: String },
    ProjectUpdated { id: String },
    ProjectDeleted { id: String },
    SkillCreated { id: String },
    SkillUpdated { id: String },
    SkillMerged { from_id: String, to_id: String },
    SkillDeleted { id: String },
    PitfallCreated { id: String },
    PitfallUpdated { id: String },
    PitfallDeleted { id: String },
    DecisionCreated { id: String },
    DecisionUpdated { id: String },
    DecisionDeleted { id: String },
    HarvestCreated { id: String },
    HarvestUpdated { id: String },
    HarvestDeleted { id: String },
    InterviewQuestionCreated { id: String },
    InterviewQuestionUpdated { id: String },
    InterviewQuestionDeleted { id: String },
    KbFolderCreated { id: String },
    KbFolderUpdated { id: String },
    KbFolderDeleted { id: String },
    KbNoteCreated { id: String },
    KbNoteUpdated { id: String },
    KbNoteDeleted { id: String },
    PromptCategoryCreated { id: String },
    PromptCategoryUpdated { id: String },
    PromptCategoryDeleted { id: String },
    PromptCreated { id: String },
    PromptUpdated { id: String },
    PromptDeleted { id: String },
    ArticleSaved { id: String },
    ArticleUpdated { id: String },
    ArticleDeleted { id: String },
    JobApplicationCreated { id: String },
    JobApplicationUpdated { id: String },
    JobApplicationDeleted { id: String },
}

type Subscriber = Arc<dyn Fn(&DomainEvent) + Send + Sync>;

/// 进程内事件总线。可克隆，所有克隆共享同一组订阅者。
#[derive(Clone, Default)]
pub struct EventBus {
    subscribers: Arc<Mutex<Vec<Subscriber>>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册订阅者，在其生命周期内接收全部事件。
    pub fn subscribe(&self, handler: impl Fn(&DomainEvent) + Send + Sync + 'static) {
        self.lock().push(Arc::new(handler));
    }

    /// 向全部订阅者派发事件。
    pub fn publish(&self, event: &DomainEvent) {
        // 先复制订阅者列表再逐个调用：不在持锁期间执行订阅者代码，
        // 否则订阅者内部再次 publish 会重复加锁而死锁
        let subscribers = self.lock().clone();
        for handler in &subscribers {
            handler(event);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Subscriber>> {
        // 锁中毒只会来自列表操作本身的 panic，列表内容依然有效，因此直接接管而不向上抛错
        self.subscribers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::{DomainEvent, EventBus};

    #[test]
    fn every_subscriber_receives_every_event() {
        let bus = EventBus::new();
        let seen_by_a = Arc::new(Mutex::new(Vec::new()));
        let seen_by_b = Arc::new(Mutex::new(Vec::new()));
        let recorder = |sink: &Arc<Mutex<Vec<String>>>| {
            let sink = Arc::clone(sink);
            move |event: &DomainEvent| {
                let (DomainEvent::ProjectCreated { id }
                | DomainEvent::ProjectUpdated { id }
                | DomainEvent::ProjectDeleted { id }
                | DomainEvent::SkillCreated { id }
                | DomainEvent::SkillUpdated { id }
                | DomainEvent::SkillDeleted { id }
                | DomainEvent::PitfallCreated { id }
                | DomainEvent::PitfallUpdated { id }
                | DomainEvent::PitfallDeleted { id }
                | DomainEvent::DecisionCreated { id }
                | DomainEvent::DecisionUpdated { id }
                | DomainEvent::DecisionDeleted { id }
                | DomainEvent::HarvestCreated { id }
                | DomainEvent::HarvestUpdated { id }
                | DomainEvent::HarvestDeleted { id }
                | DomainEvent::InterviewQuestionCreated { id }
                | DomainEvent::InterviewQuestionUpdated { id }
                | DomainEvent::InterviewQuestionDeleted { id }
                | DomainEvent::KbFolderCreated { id }
                | DomainEvent::KbFolderUpdated { id }
                | DomainEvent::KbFolderDeleted { id }
                | DomainEvent::KbNoteCreated { id }
                | DomainEvent::KbNoteUpdated { id }
                | DomainEvent::KbNoteDeleted { id }
                | DomainEvent::PromptCategoryCreated { id }
                | DomainEvent::PromptCategoryUpdated { id }
                | DomainEvent::PromptCategoryDeleted { id }
                | DomainEvent::PromptCreated { id }
                | DomainEvent::PromptUpdated { id }
                | DomainEvent::PromptDeleted { id }
                | DomainEvent::ArticleSaved { id }
                | DomainEvent::ArticleUpdated { id }
                | DomainEvent::ArticleDeleted { id }
                | DomainEvent::JobApplicationCreated { id }
                | DomainEvent::JobApplicationUpdated { id }
                | DomainEvent::JobApplicationDeleted { id }
                | DomainEvent::SkillMerged { to_id: id, .. }) = event;
                sink.lock().unwrap().push(id.clone());
            }
        };
        bus.subscribe(recorder(&seen_by_a));
        // 克隆共享同一组订阅者
        bus.clone().subscribe(recorder(&seen_by_b));

        bus.publish(&DomainEvent::ProjectCreated { id: "p1".into() });
        bus.publish(&DomainEvent::ProjectDeleted { id: "p1".into() });

        assert_eq!(*seen_by_a.lock().unwrap(), ["p1", "p1"]);
        assert_eq!(*seen_by_b.lock().unwrap(), ["p1", "p1"]);
    }

    #[test]
    fn publishing_without_subscribers_is_a_noop() {
        EventBus::new().publish(&DomainEvent::ProjectUpdated { id: "p1".into() });
    }

    #[test]
    fn a_subscriber_may_publish_reentrantly() {
        let bus = EventBus::new();
        let depth = Arc::new(Mutex::new(0));
        let recorder_bus = bus.clone();
        let recorder_depth = Arc::clone(&depth);
        bus.subscribe(move |event| {
            *recorder_depth.lock().unwrap() += 1;
            if let DomainEvent::ProjectCreated { .. } = event {
                // 订阅者内部再次派发，不应死锁
                recorder_bus.publish(&DomainEvent::ProjectUpdated { id: "p1".into() });
            }
        });
        bus.publish(&DomainEvent::ProjectCreated { id: "p1".into() });
        assert_eq!(*depth.lock().unwrap(), 2);
    }
}
