//! Bounded, replaceable audio for offline models. The recorder owns the full clip.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

const STEP: usize = 16_000 * 2 / 5;
const MIN_TOTAL_SAMPLES: usize = 16_000 / 4;
const MIN_PAUSE_SAMPLES: usize = 16_000 / 8;
const WINDOW: usize = 16_000 * 12;
pub(super) const PAUSE_TIMEOUT: Duration = Duration::from_millis(200);

pub(super) fn supported(arch: &str) -> bool {
    matches!(arch, "qwen3_asr" | "cohere" | "cohere_asr" | "cohere_v2")
}

#[derive(Default)]
pub(super) struct PreviewWindow {
    active: AtomicU64,
    audio: Mutex<Audio>,
    signal: Condvar,
    publication: Mutex<()>,
    // A stopped recording may still have a run in the shared engine.
    pub(super) inference: Mutex<()>,
}

#[derive(Default)]
struct Audio {
    samples: VecDeque<f32>,
    fresh: usize,
    last_feed: Option<Instant>,
}

impl Audio {
    fn can_step(&self) -> bool {
        self.samples.len() >= MIN_TOTAL_SAMPLES && self.fresh >= STEP
    }

    fn can_pause(&self) -> bool {
        self.samples.len() >= MIN_TOTAL_SAMPLES && self.fresh >= MIN_PAUSE_SAMPLES
    }

    fn pause_remaining(&self, pause_timeout: Duration, now: Instant) -> Option<Duration> {
        if !self.can_pause() {
            return None;
        }
        let last = self.last_feed?;
        Some(pause_timeout.saturating_sub(now.saturating_duration_since(last)))
    }
}

impl PreviewWindow {
    pub(super) fn start(&self, id: u64) {
        let _guard = self.publication.lock().unwrap();
        {
            let mut audio = self.audio.lock().unwrap();
            *audio = Audio::default();
            self.active.store(id, Ordering::Release);
        }
        self.signal.notify_all();
    }

    pub(super) fn stop(&self) -> bool {
        let _guard = self.publication.lock().unwrap();
        let was_active = {
            let mut audio = self.audio.lock().unwrap();
            *audio = Audio::default();
            self.active.swap(0, Ordering::AcqRel) != 0
        };
        self.signal.notify_all();
        was_active
    }

    pub(super) fn current(&self, id: u64) -> bool {
        self.active.load(Ordering::Acquire) == id
    }

    pub(super) fn feed(&self, frame: &[f32]) {
        if frame.is_empty() {
            return;
        }
        let id = self.active.load(Ordering::Acquire);
        if id == 0 {
            return;
        }
        let notify = {
            let mut audio = self.audio.lock().unwrap();
            if !self.current(id) {
                return;
            }
            let was_pause = audio.can_pause();
            let was_step = audio.can_step();
            let frame = &frame[frame.len().saturating_sub(WINDOW)..];
            let excess = (audio.samples.len() + frame.len()).saturating_sub(WINDOW);
            audio.samples.drain(..excess);
            audio.samples.extend(frame);
            audio.fresh = STEP.min(audio.fresh + frame.len());
            audio.last_feed = Some(Instant::now());
            (!was_pause && audio.can_pause()) || (!was_step && audio.can_step())
        };
        if notify {
            self.signal.notify_one();
        }
    }

    pub(super) fn wait_ready(&self, id: u64, pause_timeout: Duration) -> bool {
        let mut audio = self.audio.lock().unwrap();
        loop {
            if !self.current(id) {
                return false;
            }
            if audio.can_step() {
                return true;
            }
            if let Some(remaining) = audio.pause_remaining(pause_timeout, Instant::now()) {
                if remaining.is_zero() {
                    return true;
                }
                audio = self.signal.wait_timeout(audio, remaining).unwrap().0;
            } else {
                audio = self.signal.wait(audio).unwrap();
            }
        }
    }

    pub(super) fn wait_backoff(&self, id: u64, duration: Duration) -> bool {
        let deadline = Instant::now() + duration;
        let mut audio = self.audio.lock().unwrap();
        loop {
            if !self.current(id) {
                return false;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return true;
            }
            audio = self.signal.wait_timeout(audio, remaining).unwrap().0;
        }
    }

    pub(super) fn take_snapshot(&self, id: u64) -> Option<Vec<f32>> {
        let mut audio = self.audio.lock().unwrap();
        if !self.current(id) || audio.fresh == 0 || audio.samples.len() < MIN_TOTAL_SAMPLES {
            return None;
        }
        audio.fresh = 0;
        Some(audio.samples.iter().copied().collect())
    }

    pub(super) fn has_step_backlog(&self, id: u64) -> bool {
        let audio = self.audio.lock().unwrap();
        self.current(id) && audio.can_step()
    }

    // Serialize publication with stop so no stale result follows the working phase.
    pub(super) fn publish(&self, id: u64, emit: impl FnOnce()) {
        let _guard = self.publication.lock().unwrap();
        if self.current(id) {
            emit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn revisions_reuse_context_and_coalesce_backlog() {
        let window = PreviewWindow::default();
        window.start(1);
        window.feed(&vec![1.; STEP - 1]);
        assert!(window.take_snapshot(1).is_some());
        window.feed(&vec![1.; STEP]);
        let first = window.take_snapshot(1).unwrap();
        assert_eq!(first.len(), 2 * STEP - 1);
        window.feed(&vec![2.; STEP]);
        let revised = window.take_snapshot(1).unwrap();
        assert_eq!(revised.len(), 3 * STEP - 1);
        assert_eq!(&revised[2 * STEP - 1..], &vec![2.; STEP]);
        window.feed(&vec![3.; WINDOW + 1]);
        window.feed(&[4.]);
        let latest = window.take_snapshot(1).unwrap();
        assert_eq!(latest.len(), WINDOW);
        assert_eq!(latest[WINDOW - 1], 4.);
        assert!(window.take_snapshot(1).is_none());
    }

    #[test]
    fn step_feed_wakes_wait_ready_immediately() {
        let window = Arc::new(PreviewWindow::default());
        window.start(1);
        let waiter_window = Arc::clone(&window);
        let handle = thread::spawn(move || waiter_window.wait_ready(1, Duration::from_secs(5)));

        thread::sleep(Duration::from_millis(20));
        let started = Instant::now();
        window.feed(&vec![1.; STEP]);
        assert!(handle.join().unwrap());
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(window.has_step_backlog(1));
        assert_eq!(window.take_snapshot(1).unwrap().len(), STEP);
        assert!(!window.has_step_backlog(1));
    }

    #[test]
    fn pause_flushes_short_tail_then_blocks_until_new_speech() {
        let window = Arc::new(PreviewWindow::default());
        window.start(1);
        // First reach MIN_TOTAL_SAMPLES with enough fresh speech for pause flush,
        // without reaching STEP.
        window.feed(&vec![1.; MIN_TOTAL_SAMPLES]);
        let started = Instant::now();
        assert!(window.wait_ready(1, Duration::from_millis(25)));
        assert!(started.elapsed() >= Duration::from_millis(20));
        assert_eq!(window.take_snapshot(1).unwrap().len(), MIN_TOTAL_SAMPLES);

        // No fresh speech remains; wait_ready must block until stop.
        let waiter_window = Arc::clone(&window);
        let handle = thread::spawn(move || waiter_window.wait_ready(1, Duration::from_millis(25)));
        thread::sleep(Duration::from_millis(40));
        assert!(!handle.is_finished());
        assert!(window.stop());
        assert!(!handle.join().unwrap());
    }

    #[test]
    fn stop_wakes_wait_ready_immediately() {
        let window = Arc::new(PreviewWindow::default());
        window.start(1);
        let waiter_window = Arc::clone(&window);
        let handle = thread::spawn(move || waiter_window.wait_ready(1, Duration::from_secs(5)));

        thread::sleep(Duration::from_millis(20));
        let started = Instant::now();
        assert!(window.stop());
        assert!(!handle.join().unwrap());
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn late_run_cannot_publish_or_take_new_audio() {
        let window = PreviewWindow::default();
        window.start(1);
        window.feed(&vec![1.; STEP]);
        let _run = window.inference.try_lock().unwrap();
        assert!(window.stop());
        window.publish(1, || panic!());
        window.start(2);
        assert!(window.inference.try_lock().is_err());
        window.feed(&vec![2.; STEP]);
        window.publish(1, || panic!());
        assert!(window.take_snapshot(1).is_none());
        assert_eq!(window.take_snapshot(2).unwrap(), vec![2.; STEP]);
        let mut published = false;
        window.publish(2, || published = true);
        assert!(published);
    }

    #[test]
    fn publishing_does_not_hold_the_capture_lock() {
        let window = PreviewWindow::default();
        window.start(1);
        window.publish(1, || {
            assert!(window.audio.try_lock().is_ok());
            assert!(window.publication.try_lock().is_err());
        });
        assert!(window.stop());
        assert!(!window.stop());
        window.feed(&vec![1.; STEP]);
        window.start(2);
        assert!(window.take_snapshot(2).is_none());
    }

    #[test]
    fn restrict_to_offline_families() {
        for arch in ["qwen3_asr", "cohere_asr", "cohere_v2", "cohere"] {
            assert!(supported(arch));
        }
        assert!(!supported("canary_qwen"));
        assert!(!supported("whisper"));
    }
}
