//! Explicit UI placeholder status.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentStatus {
    pub component: String,
    pub ready: bool,
    pub status: String,
    pub next_step: String,
}

pub fn ui_placeholder_status() -> ComponentStatus {
    ComponentStatus {
        component: "ui".to_string(),
        ready: false,
        status: "placeholder: CLI workbench shell is available, GUI is not implemented".to_string(),
        next_step: "build a workbench view over the scenario catalog and run reports".to_string(),
    }
}
