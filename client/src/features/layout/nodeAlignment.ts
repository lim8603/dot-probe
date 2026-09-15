/**
 * 노드 여럿의 정렬 — 디자인 4차 질문 D 답(카드 머리 아래 「정렬」 행 · 동작 여섯).
 *
 * 좌표는 현장 평면 m 이고 **y 가 위**다(OL 비지리 투영 · `mapProjection`). 그래서 「위 맞춤」은
 * y 최대, 「아래 맞춤」은 y 최소다 — 화면 px(y 아래)로 생각하면 뒤집힌다. 등간격은 셋부터 뜻이
 * 있다(둘은 양 끝이라 그대로다). 자리가 바뀌지 않는 노드는 명령에 넣지 않고, 아무것도 안 바뀌면
 * null — 이력에 빈 항목을 남기지 않는다.
 */
import type { EditorCommand } from './editorCommands';
import type { OverlayNode } from './overlayTypes';

export const ALIGN_HOWS = ['left', 'right', 'top', 'bottom', 'distribute-h', 'distribute-v'] as const;
export type AlignHow = (typeof ALIGN_HOWS)[number];

export function alignNodesCommand(nodes: readonly OverlayNode[], how: AlignHow): EditorCommand | null {
  if (nodes.length < 2) return null;
  const targets = new Map<string, { x?: number; y?: number }>();
  const xs = nodes.map((n) => n.position.x);
  const ys = nodes.map((n) => n.position.y);
  switch (how) {
    case 'left': {
      const x = Math.min(...xs);
      for (const n of nodes) targets.set(n.id, { x });
      break;
    }
    case 'right': {
      const x = Math.max(...xs);
      for (const n of nodes) targets.set(n.id, { x });
      break;
    }
    case 'top': {
      const y = Math.max(...ys);
      for (const n of nodes) targets.set(n.id, { y });
      break;
    }
    case 'bottom': {
      const y = Math.min(...ys);
      for (const n of nodes) targets.set(n.id, { y });
      break;
    }
    case 'distribute-h':
    case 'distribute-v': {
      if (nodes.length < 3) return null;
      const axis = how === 'distribute-h' ? 'x' : 'y';
      const sorted = [...nodes].sort((a, b) => a.position[axis] - b.position[axis]);
      const lo = sorted[0].position[axis];
      const hi = sorted[sorted.length - 1].position[axis];
      const step = (hi - lo) / (sorted.length - 1);
      sorted.forEach((n, i) => targets.set(n.id, { [axis]: lo + step * i }));
      break;
    }
  }
  const commands: EditorCommand[] = [];
  for (const node of nodes) {
    const target = targets.get(node.id);
    if (!target) continue;
    const after = { ...node.position, ...target };
    if (after.x === node.position.x && after.y === node.position.y) continue;
    commands.push({ kind: 'move', collection: 'nodes', id: node.id, before: node.position, after });
  }
  if (commands.length === 0) return null;
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}
