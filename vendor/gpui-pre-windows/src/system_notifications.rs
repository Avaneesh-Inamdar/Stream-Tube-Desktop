//! System notifications.
//!
//! WIN7: The upstream implementation uses WinRT toast notifications
//! (`Windows.UI.Notifications` + `Windows.Data.Xml.Dom`), neither of which
//! exists on Windows 7. More importantly, any WinRT class usage makes
//! `windows-core` statically import `RoGetActivationFactory` from
//! `api-ms-win-core-winrt-l1-1-0.dll`, which makes the process fail to load on
//! Windows 7 before `main` runs.
//!
//! This build keeps the same internal API but performs no notification work, so
//! the rest of gpui (which only calls these methods when the application asks for
//! a notification) keeps working.

use std::{cell::RefCell, rc::Rc};

use gpui::{
    ForegroundExecutor, SharedString, SystemNotification, SystemNotificationResponse, Task,
};

type ResponseCallback = Rc<RefCell<Option<Box<dyn FnMut(SystemNotificationResponse)>>>>;

pub(crate) struct SystemNotificationState {
    active_tags: Vec<SharedString>,
    callback: ResponseCallback,
    _response_task: Option<Task<()>>,
}

impl SystemNotificationState {
    pub(crate) fn new() -> Self {
        Self {
            active_tags: Vec::new(),
            callback: Rc::new(RefCell::new(None)),
            _response_task: None,
        }
    }

    pub(crate) fn show(
        &mut self,
        has_package_identity: bool,
        app_identity: Option<(&str, &str)>,
        notification: SystemNotification,
    ) -> windows::core::Result<()> {
        _ = (has_package_identity, app_identity);
        // WIN7: no toast support; remember the tag so `dismiss` is a no-op too.
        if !self.active_tags.contains(&notification.tag) {
            self.active_tags.push(notification.tag.clone());
        }
        log::debug!(
            "system notifications are not supported on this Windows version (tag: {:?})",
            notification.tag
        );
        Ok(())
    }

    pub(crate) fn dismiss(&mut self, tag: &str) {
        self.active_tags.retain(|active| active.as_ref() != tag);
    }

    pub(crate) fn on_response(
        &mut self,
        _executor: &ForegroundExecutor,
        callback: Box<dyn FnMut(SystemNotificationResponse)>,
    ) {
        *self.callback.borrow_mut() = Some(callback);
    }
}
