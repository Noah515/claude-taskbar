// Browser-only dev mode: ?mock[&states=needs-permission,typing,...][&theme=light][&dpr unaffected]
import { mockIPC } from '@tauri-apps/api/mocks';
import fixture from '../../src-tauri/tests/fixtures/snapshot.example.json';
import type { AgentState, Snapshot } from './contract';

export async function installMock() {
  document.body.style.background = 'var(--bar)'; // stands in for the taskbar
  const q = new URLSearchParams(location.search);
  const snap = structuredClone(fixture) as unknown as Snapshot;
  const states = q.get('states')?.split(',') as AgentState[] | undefined;
  if (states) snap.sessions = states.map((state, i) => ({ ...snap.sessions[i % snap.sessions.length], id: `m${i}`, project: ['api-server', 'dotfiles', 'web-app', 'pcb-notes', 'scratch', 'notes'][i % 6], state, startedAtMs: i }));
  if (q.get('theme')) snap.theme = q.get('theme') as Snapshot['theme'];
  if (q.get('budget')) snap.budgetPx = +q.get('budget')!;
  mockIPC(cmd => {
    if (cmd === 'get_snapshot') return snap;
    if (cmd === 'focus_session') { console.log('focus_session'); return { ok: true, reason: null }; }
  }, { shouldMockEvents: true });
}
