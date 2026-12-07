use desktop_app_platform::{DesktopPlatform, TrayItem, TrayStatus};

#[test]
fn platform_tray_and_clipboard_integration() {
    // Arrange
    let mut p = DesktopPlatform::new();
    p.register_tray_item(TrayItem {
        bus_name: "org.test.Tray-1".into(),
        title: "Net".into(),
        icon_name: "network".into(),
        status: TrayStatus::Active,
        needs_attention: false,
    })
    .unwrap();
    // Act
    let tok = p.set_clipboard("term", vec!["text/plain".into()]).unwrap();
    // Assert
    assert_eq!(p.tray_items().len(), 1);
    assert_eq!(p.clipboard_token_for("text/plain"), Some(tok));
}
