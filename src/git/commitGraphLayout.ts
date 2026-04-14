import type { GraphCommit } from "../types/git";

const ROW_H = 30;
const LANE_W = 12;
const PAD_X = 6;
const PAD_Y = 6;
const DOT_R = 3.5;

const BRANCH_COLORS = [
  "#d095ff",
  "#00e3fd",
  "#afffd1",
  "#ffb86a",
  "#f7768e",
  "#7aa2f7",
];

const MAIN_COLOR = "#c4b5fd";

/** Stable hash for branch names or fallback ids (lane / palette index). */
function hashString(s: string): number {
  let h = 0;
  for (let i = 0; i < s.length; i++) {
    h = (h * 31 + s.charCodeAt(i)) | 0;
  }
  return Math.abs(h);
}

function firstParentId(byId: Map<string, GraphCommit>, id: string): string | undefined {
  return byId.get(id)?.parents[0];
}

/** Lexicographically smallest ref name — stable key when a commit has several refs. */
function canonicalRefKey(refNames: string[]): string {
  if (!refNames.length) return "";
  return [...refNames].sort()[0];
}

/**
 * Map each off-mainline commit to a stable group key (branch ref name from the tip walk).
 * All first-parent ancestors of a ref tip share one key so dots and edges match the branch color.
 */
function offMainlineGroupKeys(
  commits: GraphCommit[],
  main: Set<string>,
): Map<string, string> {
  const byId = new Map(commits.map((c) => [c.id, c] as const));
  const group = new Map<string, string>();

  const tips = commits.filter((c) => c.ref_names.length > 0);
  tips.sort((a, b) => canonicalRefKey(a.ref_names).localeCompare(canonicalRefKey(b.ref_names)));

  for (const tip of tips) {
    const key = canonicalRefKey(tip.ref_names);
    if (!key) continue;
    let id: string | undefined = tip.id;
    while (id) {
      if (main.has(id)) break;
      const prev = group.get(id);
      if (prev === undefined || key < prev) {
        group.set(id, key);
      }
      id = firstParentId(byId, id);
    }
  }

  return group;
}

/**
 * Trunk for lane-0 / “main” coloring — **not** tied to `HEAD`, so the graph geometry stays the
 * same when you switch branches; only labels highlight the checkout elsewhere.
 */
function mainlineStartId(commits: GraphCommit[]): string | undefined {
  if (!commits.length) return undefined;
  const tip = (name: string) => commits.find((c) => c.ref_names.includes(name))?.id;
  return tip("main") ?? tip("master") ?? commits[0].id;
}

/** First-parent chain from stable trunk (see `mainlineStartId`). */
function mainlineIds(commits: GraphCommit[]): Set<string> {
  const set = new Set<string>();
  if (!commits.length) return set;
  const byId = new Map(commits.map((c) => [c.id, c] as const));
  const start = mainlineStartId(commits);
  if (!start) return set;
  let id: string | undefined = start;
  while (id) {
    set.add(id);
    const c = byId.get(id);
    if (!c?.parents.length) break;
    id = c.parents[0];
  }
  return set;
}

/**
 * Orthogonal path with rounded elbows (VS Code / GitLens–style): vertical → smooth corner →
 * horizontal → smooth corner → vertical. Falls back to a soft cubic if there is not enough room.
 */
function edgePathMetroRounded(x1: number, yStart: number, x2: number, yEnd: number): string {
  if (Math.abs(x1 - x2) < 1) {
    return `M ${x1} ${yStart} L ${x2} ${yEnd}`;
  }

  const dy = yEnd - yStart;
  const dx = Math.abs(x2 - x1);
  // Corner “radius” (quadratic control offset) — tuned to match compact lane spacing.
  let r = Math.min(10, LANE_W * 0.55, dy * 0.22, dx * 0.45);
  r = Math.max(3.5, r);
  if (dy < 3 * r) {
    r = Math.max(2.5, dy / 3.2);
  }

  const y_h = yStart + dy * 0.5;
  if (y_h - r <= yStart || y_h + r >= yEnd || dx < 2 * r) {
    const midY = yStart + dy * 0.5;
    return `M ${x1} ${yStart} C ${x1} ${midY} ${x2} ${midY} ${x2} ${yEnd}`;
  }

  // Quadratic corners: control at the inner bend (x, y_h) so tangents line up with vertical/horizontal legs.
  if (x2 > x1) {
    return [
      `M ${x1} ${yStart}`,
      `L ${x1} ${y_h - r}`,
      `Q ${x1} ${y_h} ${x1 + r} ${y_h}`,
      `L ${x2 - r} ${y_h}`,
      `Q ${x2} ${y_h} ${x2} ${y_h + r}`,
      `L ${x2} ${yEnd}`,
    ].join(" ");
  }

  return [
    `M ${x1} ${yStart}`,
    `L ${x1} ${y_h - r}`,
    `Q ${x1} ${y_h} ${x1 - r} ${y_h}`,
    `L ${x2 + r} ${y_h}`,
    `Q ${x2} ${y_h} ${x2} ${y_h + r}`,
    `L ${x2} ${yEnd}`,
  ].join(" ");
}

export interface LayoutNode {
  commit: GraphCommit;
  row: number;
  lane: number;
  color: string;
  cx: number;
  cy: number;
}

export interface LayoutEdge {
  d: string;
  stroke: string;
}

export interface CommitGraphLayout {
  rowHeight: number;
  graphInnerWidth: number;
  svgHeight: number;
  nodes: LayoutNode[];
  edges: LayoutEdge[];
}

export function layoutCommitGraph(commits: GraphCommit[]): CommitGraphLayout {
  if (!commits.length) {
    return {
      rowHeight: ROW_H,
      graphInnerWidth: PAD_X * 2,
      svgHeight: PAD_Y * 2,
      nodes: [],
      edges: [],
    };
  }

  const main = mainlineIds(commits);
  const oidToRow = new Map<string, number>();
  commits.forEach((c, i) => oidToRow.set(c.id, i));

  const offMainGroups = offMainlineGroupKeys(commits, main);
  const lane = new Map<string, number>();
  const color = new Map<string, string>();

  for (const c of commits) {
    if (main.has(c.id)) {
      lane.set(c.id, 0);
      color.set(c.id, MAIN_COLOR);
    } else {
      const groupKey = offMainGroups.get(c.id) ?? c.id;
      const h = hashString(groupKey);
      const ln = 1 + (h % 5);
      lane.set(c.id, ln);
      color.set(c.id, BRANCH_COLORS[h % BRANCH_COLORS.length]);
    }
  }

  let maxLane = 0;
  for (const ln of lane.values()) {
    maxLane = Math.max(maxLane, ln);
  }

  const graphInnerWidth = PAD_X * 2 + (maxLane + 1) * LANE_W;
  const svgHeight = PAD_Y * 2 + commits.length * ROW_H;

  const nodes: LayoutNode[] = commits.map((c, row) => {
    const ln = lane.get(c.id) ?? 0;
    const cx = PAD_X + ln * LANE_W + LANE_W / 2;
    const cy = PAD_Y + row * ROW_H + ROW_H / 2;
    return {
      commit: c,
      row,
      lane: ln,
      color: color.get(c.id) ?? MAIN_COLOR,
      cx,
      cy,
    };
  });

  const edges: LayoutEdge[] = [];

  for (const c of commits) {
    const fromRow = oidToRow.get(c.id);
    if (fromRow === undefined) continue;
    const y1 = PAD_Y + fromRow * ROW_H + ROW_H / 2;
    const x1 = PAD_X + (lane.get(c.id) ?? 0) * LANE_W + LANE_W / 2;

    for (const pid of c.parents) {
      const toRow = oidToRow.get(pid);
      if (toRow === undefined) continue;
      const y2 = PAD_Y + toRow * ROW_H + ROW_H / 2;
      const x2 = PAD_X + (lane.get(pid) ?? 0) * LANE_W + LANE_W / 2;
      const stroke = color.get(c.id) ?? MAIN_COLOR;

      const yStart = y1 + DOT_R;
      const yEnd = y2 - DOT_R;
      const d = edgePathMetroRounded(x1, yStart, x2, yEnd);
      edges.push({ d, stroke });
    }
  }

  return {
    rowHeight: ROW_H,
    graphInnerWidth,
    svgHeight,
    nodes,
    edges,
  };
}

export { ROW_H, PAD_Y, DOT_R };
