// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/247)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
use crate::main_queue::MainQueue;
use android_activity::AndroidAppWaker;
use gpui::{PlatformDispatcher, Priority, RunnableVariant};
use parking_lot::Mutex;
use std::sync::{Arc, mpsc};
use std::thread::{self, ThreadId};
use std::time::Duration;

pub struct AndroidDispatcher {
    main_thread_id: ThreadId,
    main_queue: Arc<MainQueue<RunnableVariant>>,
    waker: AndroidAppWaker,
    background_tx: mpsc::Sender<RunnableVariant>,
}

impl AndroidDispatcher {
    pub fn new(waker: AndroidAppWaker) -> Self {
        let (background_tx, background_rx) = mpsc::channel::<RunnableVariant>();
        let rx = Arc::new(Mutex::new(background_rx));
        let worker_count = thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(2);
        for i in 0..worker_count {
            let rx = Arc::clone(&rx);
            let _ = thread::Builder::new()
                .name(format!("gpui-bg-{i}"))
                .spawn(move || {
                    loop {
                        let task = {
                            let guard = rx.lock();
                            guard.recv()
                        };
                        match task {
                            Ok(runnable) => {
                                runnable.run();
                            }
                            Err(_) => break,
                        }
                    }
                });
        }

        Self {
            main_thread_id: thread::current().id(),
            main_queue: Arc::default(),
            waker,
            background_tx,
        }
    }

    /// The work waiting for the window's thread, which the loop of `platform.rs` runs a turn at a time.
    pub fn main_queue(&self) -> &MainQueue<RunnableVariant> {
        &self.main_queue
    }
}

impl PlatformDispatcher for AndroidDispatcher {
    fn is_main_thread(&self) -> bool {
        thread::current().id() == self.main_thread_id
    }

    fn dispatch(&self, runnable: RunnableVariant, _priority: Priority) {
        if self.background_tx.send(runnable).is_err() {
            log::warn!("AndroidDispatcher background worker channel closed");
        }
    }

    fn dispatch_on_main_thread(&self, runnable: RunnableVariant, _priority: Priority) {
        self.main_queue.push(runnable);
        self.waker.wake();
    }

    fn dispatch_after(&self, duration: Duration, runnable: RunnableVariant) {
        let main_queue = Arc::clone(&self.main_queue);
        let waker = self.waker.clone();
        thread::spawn(move || {
            thread::sleep(duration);
            main_queue.push(runnable);
            waker.wake();
        });
    }

    fn spawn_realtime(&self, f: Box<dyn FnOnce() + Send>) {
        thread::spawn(f);
    }
}
