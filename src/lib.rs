#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-desktop-app-platform — desktop application platform services.
//!
//! StatusNotifier tray items, clipboard MIME-offer tracking, and
//! launcher request routing for desktop applications. Std-only.

use std::collections::BTreeMap;
use std::fmt;

/// A StatusNotifier tray item published by an application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    /// Unique bus name, e.g. "org.kde.StatusNotifierItem-1000-1".
    pub bus_name: String,
    pub title: String,
    pub icon_name: String,
    pub status: TrayStatus,
    /// Attention flag requests the panel highlight the item.
    pub needs_attention: bool,
}

/// SNI status values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayStatus {
    Passive,
    Active,
    NeedsAttention,
}

/// Clipboard content offer: which MIME types a selection can provide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardOffer {
    pub source: String, // app bus name or "primary"
    pub mime_types: Vec<String>,
    /// Opaque token handed back on paste requests.
    pub token: u64,
}

/// Platform error type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformError {
    DuplicateItem(String),
    UnknownItem(String),
    EmptyOffer,
    NoHandler(String),
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateItem(n) => write!(f, "tray item already registered: {n}"),
            Self::UnknownItem(n) => write!(f, "unknown tray item: {n}"),
            Self::EmptyOffer => write!(f, "clipboard offer has no MIME types"),
            Self::NoHandler(n) => write!(f, "no launcher handler for {n}"),
        }
    }
}

impl std::error::Error for PlatformError {}

/// The desktop app platform facade.
#[derive(Debug, Default)]
pub struct DesktopPlatform {
    tray: BTreeMap<String, TrayItem>,
    clipboard: Option<ClipboardOffer>,
    next_token: u64,
    /// launcher id → handler label (mechanism only; policy lives in callers)
    launch_handlers: BTreeMap<String, String>,
}

impl DesktopPlatform {
    pub fn new() -> Self {
        Self::default()
    }

    // ── Tray (StatusNotifier) ──────────────────────────────────────

    pub fn register_tray_item(&mut self, item: TrayItem) -> Result<(), PlatformError> {
        if self.tray.contains_key(&item.bus_name) {
            return Err(PlatformError::DuplicateItem(item.bus_name));
        }
        self.tray.insert(item.bus_name.clone(), item);
        Ok(())
    }

    pub fn unregister_tray_item(&mut self, bus_name: &str) -> Result<(), PlatformError> {
        self.tray
            .remove(bus_name)
            .map(|_| ())
            .ok_or_else(|| PlatformError::UnknownItem(bus_name.into()))
    }

    pub fn tray_items(&self) -> Vec<&TrayItem> {
        self.tray.values().collect()
    }

    pub fn set_tray_status(
        &mut self,
        bus_name: &str,
        status: TrayStatus,
    ) -> Result<(), PlatformError> {
        let item = self
            .tray
            .get_mut(bus_name)
            .ok_or_else(|| PlatformError::UnknownItem(bus_name.into()))?;
        item.status = status;
        item.needs_attention = status == TrayStatus::NeedsAttention;
        Ok(())
    }

    // ── Clipboard ──────────────────────────────────────────────────

    /// Publish a clipboard offer; returns its token for paste matching.
    pub fn set_clipboard(
        &mut self,
        source: impl Into<String>,
        mime_types: Vec<String>,
    ) -> Result<u64, PlatformError> {
        if mime_types.is_empty() {
            return Err(PlatformError::EmptyOffer);
        }
        self.next_token += 1;
        let token = self.next_token;
        self.clipboard = Some(ClipboardOffer {
            source: source.into(),
            mime_types,
            token,
        });
        Ok(token)
    }

    pub fn clear_clipboard(&mut self) {
        self.clipboard = None;
    }

    /// MIME types the current selection can provide.
    pub fn clipboard_mimes(&self) -> &[String] {
        self.clipboard
            .as_ref()
            .map(|o| o.mime_types.as_slice())
            .unwrap_or(&[])
    }

    /// Resolve a requested MIME to the offer token, if servable.
    pub fn clipboard_token_for(&self, mime: &str) -> Option<u64> {
        self.clipboard.as_ref().and_then(|o| {
            if o.mime_types.iter().any(|m| m == mime) {
                Some(o.token)
            } else {
                None
            }
        })
    }

    // ── Launcher routing ───────────────────────────────────────────

    /// Register a launch handler for an app id or URI scheme.
    pub fn register_launch_handler(&mut self, key: impl Into<String>, handler: impl Into<String>) {
        self.launch_handlers.insert(key.into(), handler.into());
    }

    /// Route a launch request; returns the handler label.
    pub fn launch(&self, target: &str) -> Result<&str, PlatformError> {
        // Exact match first, then scheme prefix ("https://..." → "https").
        if let Some(h) = self.launch_handlers.get(target) {
            return Ok(h);
        }
        if let Some((scheme, _)) = target.split_once("://") {
            if let Some(h) = self.launch_handlers.get(scheme) {
                return Ok(h);
            }
        }
        Err(PlatformError::NoHandler(target.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> TrayItem {
        TrayItem {
            bus_name: name.into(),
            title: "App".into(),
            icon_name: "app-symbolic".into(),
            status: TrayStatus::Active,
            needs_attention: false,
        }
    }

    #[test]
    fn arrange_act_assert_tray_lifecycle() {
        // Arrange
        let mut p = DesktopPlatform::new();
        // Act
        p.register_tray_item(item("org.test.Item-1")).unwrap();
        p.set_tray_status("org.test.Item-1", TrayStatus::NeedsAttention)
            .unwrap();
        // Assert
        let items = p.tray_items();
        assert_eq!(items.len(), 1);
        assert!(items[0].needs_attention);
        assert_eq!(p.unregister_tray_item("org.test.Item-1"), Ok(()));
        assert!(matches!(
            p.unregister_tray_item("org.test.Item-1"),
            Err(PlatformError::UnknownItem(_))
        ));
    }

    #[test]
    fn tray_duplicate_rejected() {
        // Arrange
        let mut p = DesktopPlatform::new();
        p.register_tray_item(item("dup")).unwrap();
        // Act / Assert
        assert_eq!(
            p.register_tray_item(item("dup")),
            Err(PlatformError::DuplicateItem("dup".into()))
        );
    }

    #[test]
    fn clipboard_offer_and_token_matching() {
        // Arrange
        let mut p = DesktopPlatform::new();
        // Act
        let tok = p
            .set_clipboard("editor", vec!["text/plain".into(), "text/html".into()])
            .unwrap();
        // Assert
        assert_eq!(p.clipboard_mimes().len(), 2);
        assert_eq!(p.clipboard_token_for("text/html"), Some(tok));
        assert_eq!(p.clipboard_token_for("image/png"), None);
        assert!(p.set_clipboard("x", vec![]).is_err());
        p.clear_clipboard();
        assert!(p.clipboard_mimes().is_empty());
    }

    #[test]
    fn launcher_routes_exact_and_scheme() {
        // Arrange
        let mut p = DesktopPlatform::new();
        p.register_launch_handler("firefox.desktop", "browser");
        p.register_launch_handler("https", "browser");
        // Act / Assert
        assert_eq!(p.launch("firefox.desktop"), Ok("browser"));
        assert_eq!(p.launch("https://example.com"), Ok("browser"));
        assert!(matches!(
            p.launch("unknown.desktop"),
            Err(PlatformError::NoHandler(_))
        ));
    }
}
