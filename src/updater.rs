//! Native Sparkle updates for packaged builds. Development runs link no framework.

#[derive(Clone, Debug, Default)]
#[cfg_attr(not(sparkle), allow(dead_code))]
pub enum UpdateState {
    #[default]
    Idle,
    Ready {
        version: String,
    },
    Available {
        version: String,
    },
    #[cfg(sparkle)]
    Failed,
    #[cfg(sparkle)]
    Busy,
}

impl UpdateState {
    pub fn menu_label(&self) -> String {
        match self {
            Self::Idle if !cfg!(sparkle) => "View Releases…".to_owned(),
            Self::Idle => "Check for Updates…".to_owned(),
            Self::Ready { version } => format!("Restart to Update (v{version})"),
            Self::Available { version } => format!("View Update (v{version})…"),
            #[cfg(sparkle)]
            Self::Failed => "Update Failed — Retry…".to_owned(),
            #[cfg(sparkle)]
            Self::Busy => "Checking for Updates…".to_owned(),
        }
    }

    pub fn menu_enabled(&self) -> bool {
        #[cfg(sparkle)]
        {
            !matches!(self, Self::Busy)
        }
        #[cfg(not(sparkle))]
        {
            true
        }
    }
}

#[cfg(sparkle)]
#[allow(unsafe_code)]
mod native {
    use super::UpdateState;
    use std::ffi::{CStr, c_char};
    use std::sync::OnceLock;

    type Listener = Box<dyn Fn(UpdateState) + Send + Sync>;
    static LISTENER: OnceLock<Listener> = OnceLock::new();

    unsafe extern "C" {
        fn sc_start_updater(report: extern "C" fn(*const c_char, bool, bool, bool));
        fn sc_check_for_updates();
    }

    extern "C" fn report(version: *const c_char, ready: bool, failed: bool, busy: bool) {
        let state = if failed {
            UpdateState::Failed
        } else if busy {
            UpdateState::Busy
        } else if version.is_null() {
            UpdateState::Idle
        } else {
            // The Objective-C delegate owns this UTF-8 string only for this call.
            let version = unsafe { CStr::from_ptr(version) }
                .to_string_lossy()
                .into_owned();
            if ready {
                UpdateState::Ready { version }
            } else {
                UpdateState::Available { version }
            }
        };
        if let Some(listener) = LISTENER.get() {
            listener(state);
        }
    }

    pub fn start(listener: impl Fn(UpdateState) + Send + Sync + 'static) {
        if LISTENER.set(Box::new(listener)).is_ok() {
            // Both bridge functions enqueue work on the AppKit main queue.
            unsafe { sc_start_updater(report) };
        }
    }

    pub fn check() {
        unsafe { sc_check_for_updates() };
    }
}

#[cfg(sparkle)]
pub use native::{check, start};
