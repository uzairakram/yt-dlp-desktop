//! Events emitted by the core; any front end can subscribe to the broadcast
//! channel (section 6.1).

use serde::{Deserialize, Serialize};

use crate::error::FailureInfo;
use crate::process::StreamKind;
use crate::progress::ProgressUpdate;
use crate::task::{HistoryEntry, Task, TaskState};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CoreEvent {
    TaskUpdated {
        task: Box<Task>,
    },
    TaskProgress {
        task_id: String,
        state: TaskState,
        progress: ProgressUpdate,
    },
    TaskLog {
        task_id: String,
        stream: StreamKind,
        line: String,
    },
    TaskCompleted {
        task: Box<Task>,
        history: Box<HistoryEntry>,
    },
    TaskFailed {
        task: Box<Task>,
        failure: FailureInfo,
    },
    QueueChanged,
    HistoryChanged,
    SettingsChanged,
    DependenciesChanged,
}
