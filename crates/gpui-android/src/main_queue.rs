// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The work waiting for the window's thread, run a turn at a time (K0426): the loop of `platform.rs` looks at the touches and keys between two turns.
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::time::Duration;

/// How long the loop sleeps when nothing waits: a touch, a key or `AndroidAppWaker` wakes it before.
const IDLE: Duration = Duration::from_millis(50);

pub struct MainQueue<T>(Mutex<VecDeque<T>>);

impl<T> Default for MainQueue<T> {
    fn default() -> Self {
        Self(Mutex::new(VecDeque::new()))
    }
}

impl<T> MainQueue<T> {
    pub fn push(&self, work: T) {
        self.0.lock().push_back(work);
    }

    /// Runs what waited when the turn began, in the order it came. What comes meanwhile (work done in pieces puts its next piece here) waits for the next turn: run at once, such
    /// work kept the loop from the input until its end, and Android asked whether to close the app ("isn't responding", 5 s).
    pub fn run_turn(&self, mut run: impl FnMut(T)) {
        let waiting = self.0.lock().len();
        for _ in 0..waiting {
            // (Not held while the work runs: it may push.)
            let Some(work) = self.0.lock().pop_front() else { break };
            run(work);
        }
    }

    /// How long the loop may wait for an event before its next turn: not at all while work, or a frame (`frame`), waits.
    pub fn may_sleep(&self, frame: bool) -> Duration {
        if frame || !self.0.lock().is_empty() { Duration::ZERO } else { IDLE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Work that puts its next piece in the queue takes one piece a turn, behind what came before it, and nothing is lost or passes another.
    #[test]
    fn a_turn_runs_what_waited_and_leaves_what_comes() {
        let queue = MainQueue::default();
        for work in ["load 1", "tap", "draw"] {
            queue.push(work);
        }
        let mut ran = Vec::new();
        queue.run_turn(|work| {
            ran.push(work);
            if work == "load 1" {
                queue.push("load 2");
            }
        });
        assert_eq!(ran, ["load 1", "tap", "draw"], "the next piece waits, so the loop comes to the input");
        queue.push("after");
        ran.clear();
        queue.run_turn(|work| ran.push(work));
        assert_eq!(ran, ["load 2", "after"], "in the order they came");
        queue.run_turn(|_| panic!("nothing is left"));
    }

    /// The loop does not sleep on work left for the next turn, nor on a frame asked for.
    #[test]
    fn the_loop_sleeps_only_when_nothing_waits() {
        let queue = MainQueue::default();
        assert_eq!(queue.may_sleep(false), IDLE);
        assert_eq!(queue.may_sleep(true), Duration::ZERO);
        queue.push(1);
        assert_eq!(queue.may_sleep(false), Duration::ZERO);
        queue.run_turn(|n| if n < 3 { queue.push(n + 1) });
        assert_eq!(queue.may_sleep(false), Duration::ZERO, "a piece was put in during the turn");
        queue.run_turn(|_| {});
        assert_eq!(queue.may_sleep(false), IDLE);
    }
}
