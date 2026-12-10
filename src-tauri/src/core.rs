//! One thread owns the State: applies inputs, ticks every 5 s, emits coalesced snapshots.
use crate::{facts, model::*, reducer};
use std::collections::HashMap;
use std::sync::{mpsc::{channel, RecvTimeoutError, Sender}, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub struct CoreHandle {
    pub tx: Sender<Input>,
    /// session_id -> window, kept current after every change (focus_session reads it)
    pub windows: Arc<Mutex<HashMap<String, WindowRef>>>,
}

pub fn now_ms() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64 }

const TICK: Duration = Duration::from_secs(5);
const MIN_GAP: Duration = Duration::from_millis(50);

pub fn spawn(sink: Box<dyn Fn(Snapshot) + Send>, on_notify: Box<dyn Fn(Notify) + Send>, env: Arc<Mutex<SnapshotEnv>>) -> CoreHandle {
    let (tx, rx) = channel::<Input>();
    let windows = Arc::new(Mutex::new(HashMap::new()));
    let win = windows.clone();
    std::thread::spawn(move || {
        let mut st = State::default();
        let mut seq = 0u64;
        let mut tick_due = Instant::now() + TICK;
        let mut last_emit: Option<Instant> = None;
        let mut changed = false;
        loop {
            let mut batch = vec![];
            match rx.recv_timeout(tick_due.saturating_duration_since(Instant::now())) {
                Ok(i) => batch.push(i),
                Err(RecvTimeoutError::Timeout) => { batch.push(Input::Tick(facts::gather(&st))); tick_due = Instant::now() + TICK; }
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if let Some(t) = last_emit { if let Some(rest) = MIN_GAP.checked_sub(t.elapsed()) { std::thread::sleep(rest); } }
            while let Ok(i) = rx.try_recv() { batch.push(i); }
            for i in batch {
                for fx in reducer::reduce(&mut st, i, now_ms()) {
                    match fx { Effect::Changed => changed = true, Effect::Notify(n) => on_notify(n) }
                }
            }
            if changed {
                changed = false;
                seq += 1;
                *win.lock().unwrap() = st.sessions.iter().filter_map(|s| s.window.map(|w| (s.id.clone(), w))).collect();
                let e = env.lock().unwrap().clone();
                let mut snap = reducer::snapshot(&st, now_ms(), &e);
                snap.seq = seq;
                sink(snap);
                last_emit = Some(Instant::now());
            }
        }
    });
    let _ = tx.send(Input::Refresh); // first snapshot
    CoreHandle { tx, windows }
}
