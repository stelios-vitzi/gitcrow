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

function hashLane(id: string): number {
  let h = 0;
  for (let i = 0; i < id.length; i++) {
    h = (h * 31 + id.charCodeAt(i)) | 0;
  }
  return Math.abs(h) % BRANCH_COLORS.length;
}

/** First-parent chain from current HEAD — drawn on lane 0 (main). */
function mainlineIds(commits: GraphCommit[]): Set<string> {
  const set = new Set<string>();
  if (!commits.length) return set;
  const byId = new Map(commits.map((c) => [c.id, c] as const));
  const start = commits.find((c) => c.is_head)?.id ?? commits[0].id;
  let id: string | undefined = start;
  while (id) {
    set.add(id);
    const c = byId.get(id);
    if (!c?.parents.length) break;
    id = c.parents[0];
  }
  return set;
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

  let offMain = 0;
  const lane = new Map<string, number>();
  const color = new Map<string, string>();

  for (const c of commits) {
    if (main.has(c.id)) {
      lane.set(c.id, 0);
      color.set(c.id, MAIN_COLOR);
    } else {
      offMain += 1;
      const ln = 1 + (offMain % 5);
      lane.set(c.id, ln);
      color.set(c.id, BRANCH_COLORS[hashLane(c.id) % BRANCH_COLORS.length]);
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

      let d: string;
      if (Math.abs(x1 - x2) < 1) {
        d = `M ${x1} ${y1 + DOT_R} L ${x2} ${y2 - DOT_R}`;
      } else {
        const yMid = (y1 + y2) / 2;
        d = `M ${x1} ${y1 + DOT_R} L ${x1} ${yMid} L ${x2} ${yMid} L ${x2} ${y2 - DOT_R}`;
      }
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
