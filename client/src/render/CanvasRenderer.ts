import type { MapRenderer, RenderRobot } from './MapRenderer';

const ROBOT_RADIUS_PX = 8;
const PADDING_PX = 48;
const DEFAULT_LIVE_COLOR = '#1565C0'; // theme.palette.primary.main 기본값
const DEFAULT_SEED_COLOR = '#F57C00'; // theme.palette.warning.main 기본값

type Projection = (x: number, y: number) => [number, number];

/** 생성 옵션 — 마커 색은 MUI 테마에서 주입(단일 출처). 미지정 시 기본 상수 사용. */
export interface CanvasRendererOptions {
  liveColor?: string;
  seedColor?: string;
}

/**
 * Canvas 2D 기반 MapRenderer 구현 (ui_spec §5.4).
 *
 * 배경 타일(World Pack) 없이 로봇 pose(x,y,theta)만 오토핏하여 렌더한다.
 * live 는 채운 원/실선/불투명, seed 는 빈 원/점선/반투명으로 "추정치" 를 구분한다.
 */
export class CanvasRenderer implements MapRenderer {
  private container: HTMLElement | null = null;
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private robots: RenderRobot[] = [];
  private resizeObserver: ResizeObserver | null = null;
  private readonly liveColor: string;
  private readonly seedColor: string;

  // 마지막으로 백킹버퍼에 적용한 크기/DPR — 변할 때만 재할당(매 프레임 churn 방지).
  private appliedW = 0;
  private appliedH = 0;
  private appliedDpr = 0;

  constructor(options: CanvasRendererOptions = {}) {
    this.liveColor = options.liveColor ?? DEFAULT_LIVE_COLOR;
    this.seedColor = options.seedColor ?? DEFAULT_SEED_COLOR;
  }

  initialize(container: HTMLElement): void {
    this.container = container;
    const canvas = document.createElement('canvas');
    canvas.style.width = '100%';
    canvas.style.height = '100%';
    canvas.style.display = 'block';
    container.appendChild(canvas);
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');

    this.resizeObserver = new ResizeObserver(() => this.draw());
    this.resizeObserver.observe(container);
    this.draw();
  }

  setRobotPositions(robots: RenderRobot[]): void {
    this.robots = robots;
    this.draw();
  }

  destroy(): void {
    this.resizeObserver?.disconnect();
    if (this.canvas && this.container?.contains(this.canvas)) {
      this.container.removeChild(this.canvas);
    }
    this.container = null;
    this.canvas = null;
    this.ctx = null;
    this.robots = [];
    this.resizeObserver = null;
  }

  private draw(): void {
    const { canvas, ctx, container } = this;
    if (!canvas || !ctx || !container) return;

    const dpr = window.devicePixelRatio || 1;
    const w = container.clientWidth;
    const h = container.clientHeight;
    if (w === 0 || h === 0) return;

    // 크기/DPR 이 실제로 바뀐 경우에만 백킹버퍼 재할당 + transform 재설정.
    if (w !== this.appliedW || h !== this.appliedH || dpr !== this.appliedDpr) {
      canvas.width = w * dpr;
      canvas.height = h * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      this.appliedW = w;
      this.appliedH = h;
      this.appliedDpr = dpr;
    }

    ctx.clearRect(0, 0, w, h);
    ctx.fillStyle = '#FAFAFA';
    ctx.fillRect(0, 0, w, h);

    if (this.robots.length === 0) {
      this.drawEmpty(ctx, w, h);
      return;
    }

    const project = this.makeProjection(w, h);
    for (const robot of this.robots) {
      this.drawRobot(ctx, robot, project);
    }
  }

  /** world(x,y 미터) → screen(px). 전체 로봇 bounds 오토핏 + Y 뒤집기. */
  private makeProjection(w: number, h: number): Projection {
    // reduce 루프로 bounds 계산 — 스프레드(Math.min(...arr)) 의 배열 할당/스택 한계 회피.
    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    for (const r of this.robots) {
      if (r.x < minX) minX = r.x;
      if (r.x > maxX) maxX = r.x;
      if (r.y < minY) minY = r.y;
      if (r.y > maxY) maxY = r.y;
    }
    // 단일/동일 좌표 보호 — 최소 2m 폭 확보.
    if (maxX - minX < 1) {
      minX -= 1;
      maxX += 1;
    }
    if (maxY - minY < 1) {
      minY -= 1;
      maxY += 1;
    }

    // 컨테이너가 패딩(2*48px)보다 작아도 scale 이 음수가 되지 않도록 가용 폭을 하한 처리.
    const availW = Math.max(w - 2 * PADDING_PX, 1);
    const availH = Math.max(h - 2 * PADDING_PX, 1);
    const scale = Math.min(availW / (maxX - minX), availH / (maxY - minY));

    return (x, y) => [
      PADDING_PX + (x - minX) * scale,
      h - (PADDING_PX + (y - minY) * scale), // world Y up → screen Y down
    ];
  }

  private drawRobot(
    ctx: CanvasRenderingContext2D,
    robot: RenderRobot,
    project: Projection,
  ): void {
    const [px, py] = project(robot.x, robot.y);
    const isSeed = robot.source === 'seed';
    const color = isSeed ? this.seedColor : this.liveColor;

    ctx.globalAlpha = isSeed ? 0.55 : 1;
    ctx.lineWidth = 2;
    ctx.strokeStyle = color;
    ctx.fillStyle = color;

    // 본체 — seed 는 점선 빈 원, live 는 채운 원.
    ctx.beginPath();
    ctx.setLineDash(isSeed ? [4, 3] : []);
    ctx.arc(px, py, ROBOT_RADIUS_PX, 0, Math.PI * 2);
    if (isSeed) ctx.stroke();
    else ctx.fill();
    ctx.setLineDash([]);

    // 방향(theta 라디안). canvas Y 뒤집힘 → sin 부호 반전.
    const heading = ROBOT_RADIUS_PX * 2;
    ctx.beginPath();
    ctx.moveTo(px, py);
    ctx.lineTo(px + Math.cos(robot.theta) * heading, py - Math.sin(robot.theta) * heading);
    ctx.stroke();

    // 라벨 (robotId 앞 6자).
    ctx.globalAlpha = isSeed ? 0.7 : 1;
    ctx.fillStyle = '#424242';
    ctx.font = '11px sans-serif';
    ctx.fillText(robot.robotId.slice(0, 6), px + ROBOT_RADIUS_PX + 4, py - ROBOT_RADIUS_PX);

    ctx.globalAlpha = 1;
  }

  private drawEmpty(ctx: CanvasRenderingContext2D, w: number, h: number): void {
    ctx.fillStyle = '#9E9E9E';
    ctx.font = '13px sans-serif';
    ctx.textAlign = 'center';
    ctx.fillText('로봇 위치 수신 대기 중…', w / 2, h / 2);
    ctx.textAlign = 'start';
  }
}
