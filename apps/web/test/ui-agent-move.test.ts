/**
 * Unit tests for browser floating Roadie agent geometry, edge-snap docking, and
 * backwards-compatible workspace persistence.
 */
import { describe, expect, it } from 'vitest';
import { clampAgentRect, detectDockSnap, readWorkspace, setAgentPlacement, workspace } from '../src/ui/frame/workspace';

describe('floating browser Roadie agent placement', () => {
  it('defaults older workspace JSON to docked with null rect', () => {
    const ws = readWorkspace({ panelLeft: true });
    expect(ws.panelLeft).toBe(true);
    expect(ws.agentMode).toBe('docked');
    expect(ws.agentRect).toBeNull();
  });

  it('clamps oversized and off-screen floating rects inside the viewport', () => {
    const vp = { width: 1280, height: 800 };
    const clamped = clampAgentRect({ x: -200, y: 900, width: 900, height: 1200 }, vp);
    expect(clamped.width).toBe(620);
    expect(clamped.height).toBe(784);
    expect(clamped.x).toBe(8);
    expect(clamped.y).toBe(8);
  });

  it('detects left and right dock snap zones accurately', () => {
    const vp = { width: 1280, height: 800 };
    expect(detectDockSnap({ x: 8, y: 80, width: 420, height: 600 }, vp)).toBe('left');
    expect(detectDockSnap({ x: 850, y: 80, width: 420, height: 600 }, vp)).toBe('right');
    expect(detectDockSnap({ x: 300, y: 80, width: 420, height: 600 }, vp)).toBeNull();
  });

  it('updates and resets agent placement via workspace store', () => {
    setAgentPlacement('floating', { x: 120, y: 90, width: 420, height: 620 });
    expect(workspace.get().agentMode).toBe('floating');
    expect(workspace.get().agentRect?.x).toBe(120);
    workspace.set(readWorkspace(null));
    expect(workspace.get().agentMode).toBe('docked');
    expect(workspace.get().agentRect).toBeNull();
  });
});
