//! Background execution. Heavy work (decoding, CDCH, pixel differences, exports) runs
//! on one worker thread so the interface stays responsive; results are delivered back
//! on the UI thread. `Inline` mode runs everything synchronously for deterministic
//! interface tests.

use std::rc::Rc;
use std::sync::mpsc;

use crate::controller::{with_inner, Inner};

type Job = Box<dyn FnOnce() + Send>;

/// How jobs are executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecMode {
    /// Synchronously on the calling (UI) thread.
    Inline,
    /// On a dedicated worker thread.
    Threaded,
}

pub struct Executor {
    mode: ExecMode,
    tx: Option<mpsc::Sender<Job>>,
}

impl Executor {
    pub fn new(mode: ExecMode) -> Self {
        let tx = match mode {
            ExecMode::Inline => None,
            ExecMode::Threaded => {
                let (tx, rx) = mpsc::channel::<Job>();
                std::thread::Builder::new()
                    .name("studio-worker".into())
                    .spawn(move || {
                        for job in rx {
                            job();
                        }
                    })
                    .expect("spawn worker thread");
                Some(tx)
            }
        };
        Self { mode, tx }
    }

    pub fn mode(&self) -> ExecMode {
        self.mode
    }

    /// Run `job` in the background and `done` with its result on the UI thread.
    /// `done` receives the controller; it is dropped silently if the controller is gone.
    pub fn run<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&Rc<Inner>, T) + Send + 'static,
    ) {
        match &self.tx {
            None => {
                let result = job();
                with_inner(|inner| done(inner, result));
            }
            Some(tx) => {
                let job: Job = Box::new(move || {
                    let result = job();
                    // Fails only when the event loop has terminated; nothing to report then.
                    let _ = slint::invoke_from_event_loop(move || {
                        with_inner(|inner| done(inner, result))
                    });
                });
                if tx.send(job).is_err() {
                    eprintln!("cdch-research-studio: worker thread stopped");
                }
            }
        }
    }
}
