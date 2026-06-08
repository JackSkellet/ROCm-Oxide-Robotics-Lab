use lab_ui_placeholder::ui_placeholder_status;

#[test]
fn ui_status_is_explicitly_a_placeholder_not_a_gui_claim() {
    let status = ui_placeholder_status();

    assert_eq!(status.component, "ui");
    assert!(!status.ready);
    assert!(status.status.contains("placeholder"));
    assert!(status.next_step.contains("workbench"));
}
