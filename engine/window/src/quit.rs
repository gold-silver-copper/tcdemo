//! Quit signals (SIGTERM, SIGINT, SIGHUP) while a game runs, for the window
//! loop and the scripted runner alike: they set a flag the loop checks, so the
//! game is asked to close and the loop ends instead of the process dying under
//! a frame in flight. A second signal while the first is handled exits at once
//! (status 1). When a run ends its handlers are removed, and when no run is
//! left a later signal does what it did before: the default action.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Watching for quit signals; dropping it stops watching.
pub(crate) struct QuitSignals {
    requested: Arc<AtomicBool>,
    #[cfg(unix)]
    ids: Vec<signal_hook::SigId>,
    /// Counted among the active runs (only once fully set up).
    #[cfg(unix)]
    counted: bool,
}

#[cfg(unix)]
mod os {
    use super::*;
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use std::sync::OnceLock;

    pub const SIGNALS: [i32; 3] = [SIGTERM, SIGINT, SIGHUP];

    /// How many runs are watching now. Guarded with [`idle`]'s flag so a run
    /// starting and one ending never interleave.
    pub static ACTIVE: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

    /// Set while no run is watching: the signal then takes its default action.
    /// signal-hook keeps its own handler installed after its actions are
    /// removed and never runs a default action itself, so without this a
    /// signal after a run would be swallowed. Installed once per process.
    pub fn idle() -> Result<&'static Arc<AtomicBool>, String> {
        static IDLE: OnceLock<Result<Arc<AtomicBool>, String>> = OnceLock::new();
        IDLE.get_or_init(|| {
            let idle = Arc::new(AtomicBool::new(true));
            for sig in SIGNALS {
                signal_hook::flag::register_conditional_default(sig, idle.clone())
                    .map_err(|e| format!("cannot watch for quit signals: {e}"))?;
            }
            Ok(idle)
        })
        .as_ref()
        .map_err(Clone::clone)
    }
}

impl QuitSignals {
    #[cfg(unix)]
    pub fn watch() -> Result<QuitSignals, String> {
        let idle = os::idle()?;
        let requested = Arc::new(AtomicBool::new(false));
        // Built up in place, so an error part way drops it and removes what was registered.
        let mut q = QuitSignals {
            requested: requested.clone(),
            ids: Vec::new(),
            counted: false,
        };
        for sig in os::SIGNALS {
            let refused = |e: std::io::Error| format!("cannot watch for quit signals: {e}");
            // Registered first, so it sees the flag as the earlier signal left it.
            q.ids.push(
                signal_hook::flag::register_conditional_shutdown(sig, 1, requested.clone())
                    .map_err(refused)?,
            );
            q.ids
                .push(signal_hook::flag::register(sig, requested.clone()).map_err(refused)?);
        }
        let mut active = os::ACTIVE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *active += 1;
        idle.store(false, Ordering::SeqCst);
        q.counted = true;
        drop(active);
        Ok(q)
    }

    /// Elsewhere signals are left as they are.
    #[cfg(not(unix))]
    pub fn watch() -> Result<QuitSignals, String> {
        Ok(QuitSignals {
            requested: Arc::new(AtomicBool::new(false)),
        })
    }

    /// A quit signal has arrived.
    pub fn requested(&self) -> bool {
        self.requested.load(Ordering::SeqCst)
    }

    /// The flag itself, for a thread that wakes the window loop.
    pub fn flag(&self) -> Arc<AtomicBool> {
        self.requested.clone()
    }
}

impl Drop for QuitSignals {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            for id in self.ids.drain(..) {
                signal_hook::low_level::unregister(id);
            }
            // Signals go back to their default only when the last run ends.
            if self.counted {
                let mut active = os::ACTIVE
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                *active = active.saturating_sub(1);
                if *active == 0
                    && let Ok(idle) = os::idle()
                {
                    idle.store(true, Ordering::SeqCst);
                }
            }
        }
    }
}
