//! Placeholder: Transcript stats.
use serde::Serialize;
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Stats { pub sessions: u32 }
pub fn compute_today() -> Stats { Stats::default() }
