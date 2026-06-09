# ROS2 Plan

The current repository has no ROS2 dependency and no bridge implementation. The `lab-ros2-placeholder` crate only reports that status.

Planned bridge topics include:

- RGB image
- Depth image
- Segmentation image
- LiDAR point cloud
- TF transforms
- Reset/control commands

The bridge should consume scenario and sensor metadata from `rocm-oxide-sim` outputs rather than inventing separate frame conventions.
Robot placeholders add project-level names and robot-mounted sensor poses that can later seed TF frames. The current repository still has no ROS2 dependency, node, publisher, subscriber, or bridge runtime.
