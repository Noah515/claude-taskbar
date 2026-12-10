//! Placeholder: OAuth usage poller.
use crate::model::Input;
use std::sync::{atomic::AtomicBool, mpsc::Sender, Arc};
pub fn spawn(_tx: Sender<Input>, _activity: Arc<AtomicBool>, _stop: Arc<AtomicBool>) {}
