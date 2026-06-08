//! Explicit ROS 2 placeholder status.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentStatus {
    pub component: String,
    pub ready: bool,
    pub status: String,
    pub next_step: String,
}

pub fn ros2_placeholder_status() -> ComponentStatus {
    ComponentStatus {
        component: "ros2".to_string(),
        ready: false,
        status: "placeholder: no ROS 2 bridge, launch files, or message packages are wired yet"
            .to_string(),
        next_step: "define message schemas and bridge dataset/scenario events into ROS 2"
            .to_string(),
    }
}
