use lab_ros2_placeholder::ros2_placeholder_status;

#[test]
fn ros2_status_is_explicitly_a_placeholder_not_bridge_claim() {
    let status = ros2_placeholder_status();

    assert_eq!(status.component, "ros2");
    assert!(!status.ready);
    assert!(status.status.contains("placeholder"));
    assert!(status.next_step.contains("message"));
}
