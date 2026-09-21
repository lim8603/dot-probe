/**
 * 편집기 속성 카드 — 노드 · 링크 · 영역 · 포트 · 설비가 **한 틀**을 쓴다(디자인 4차 M16 · ADR-072).
 *
 * 틀 = 머리(종류 낱말 · id 입력 · 오른쪽 끝 `trash`) → 오류 · 경고 한 줄(문제가 있을 때만) → 속성
 * 행(라벨 84 왼쪽 · 값 오른쪽 · 규칙 36) → 순서 식별 → 종류 → 기하 → 운행 → 사용. 같은 종류를 여럿
 * 고르면 같은 카드가 머리를 「n개 선택」으로 바꾸고 **공통 값만** 든다 — 하나에만 뜻이 있는 칸(id ·
 * 라벨 · 위치 · 시작 · 도착 · 이름 · 꼭짓점)은 숨기고, 값이 갈리면 「여러 값」이다. 노드 여럿이면
 * 「정렬」 행이 선다(질문 D).
 *
 * 노드 타입 콤보는 시안에 「계약 준비 중 *」 로 있으나 계약이 없어 두지 않는다(규칙 30). 경고
 * 판정(도달 불가 · 배경 교차)은 편집기에 없으므로 오류 한 줄은 중복 id 뿐이다.
 */
import { type ReactNode, useState } from 'react';
import { Link as RouterLink } from 'react-router-dom';
import {
  Autocomplete,
  Box,
  Button,
  Chip,
  Divider,
  IconButton,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';

import {
  AlignBottom,
  AlignLeft,
  AlignRight,
  AlignTop,
  DeleteOutline as DeleteOutlineIcon,
  DistributeH,
  DistributeV,
  ErrorOutline as ErrorOutlineIcon,
  Info as InfoIcon,
  MyLocation as MyLocationIcon,
  WarningAmber as WarningAmberIcon,
  type SvgIconComponent,
} from '../../components/icons';
import { CardRow, CardValue } from '../../components/master/CardRow';
import { COMBO_CHEVRON_LEFT_SX } from '../../components/master/fieldStyles';
import NumberField from '../../components/master/NumberField';
import { type CellArray, listGeometryOf } from '../../components/master/cellArray';
import { directionOf, type StageTimeout } from '../../components/master/equipmentPortList';
import PortLayout from '../../components/master/PortLayout';
import { PortDirectionField, PortOffsetField } from '../../components/master/portFields';
import { type EditorCommand, type LinkEnd, linkEndPatch, portsOnNode } from './editorCommands';
import { ALIGN_HOWS, type AlignHow, alignNodesCommand } from './nodeAlignment';
import {
  ZONE_TAXONOMY,
  type OverlayDocument,
  type OverlayEquipment,
  type OverlayLink,
  type OverlayNode,
  type OverlayPort,
  type OverlayPose,
  type OverlayZone,
  type ZoneTaxonomy,
  isUnitPort,
  portEnabled,
} from './overlayTypes';

/** 라벨 열 폭 — 디자인 4차 M16(편집기 카드 84 · 설비 속성 카드 96). */
const LABEL = 84;

/**
 * probe-world `node_constraint` 의 well-known 값 — freeSolo 라 목록 밖도 허용.
 * 화면 낱말은 로케일 `layoutEditor.properties.constraint.*`(규칙 37) · 목록 밖 값은 그대로.
 */
const NODE_CONSTRAINT_OPTIONS = ['charging-only', 'no-stop'];

type Run = (command: EditorCommand, options?: { canvasAlreadyUpdated?: boolean }) => void;

const degOf = (theta: number) => Math.round(((theta * 180) / Math.PI) * 10) / 10;
const radOf = (deg: number) => (deg * Math.PI) / 180;
/** 계약은 m, 화면은 mm 정수(디자인 4차 계약 요청 1 — 환산은 구현). */
const mmOf = (meters: number) => Math.round(meters * 1000);
const metersOf = (mm: number) => mm / 1000;

/** 여럿의 공통 값 — 전부 같으면 그 값, 갈리면 `mixed`. */
function commonValue<T>(values: readonly T[]): { value: T; mixed: false } | { mixed: true } {
  if (values.length === 0) return { mixed: true };
  return values.every((v) => v === values[0]) ? { value: values[0], mixed: false } : { mixed: true };
}

function Row({ label, children, testId }: { label: ReactNode; children: ReactNode; testId?: string }) {
  return (
    <CardRow label={label} labelWidth={LABEL} testId={testId}>
      {children}
    </CardRow>
  );
}

/* ───────────────────────── 틀 ───────────────────────── */

/**
 * 카드 머리 + 오류 · 경고 줄. `idValue` 가 있으면 id 를 고치는 입력이 서고, `count` 가 둘 이상이면
 * 「n개 선택」 글자가 그 자리를 잇는다. `readId` 는 고칠 수 없는 식별자(포트 키 · 설비 이름).
 */
export function CardFrame({
  kind,
  idValue,
  onRename,
  idTaken,
  readId,
  count = 1,
  onDelete,
  readOnly,
  testId,
  warnings = [],
  children,
}: {
  kind: 'zone' | 'node' | 'link' | 'port' | 'equipment';
  idValue?: string;
  onRename?: (next: string) => boolean;
  /** 방금 적은 id 가 이미 있는가 — 그 칸 붉은 테두리 + 「중복 id」 한 줄. */
  idTaken?: (candidate: string) => boolean;
  readId?: ReactNode;
  count?: number;
  onDelete?: () => void;
  readOnly: boolean;
  testId?: string;
  /** 문제가 있을 때만 머리 아래 한 줄씩 — 낱말 하나(「접점 노드 없음」), 사유 문장은 툴팁이 든다. */
  warnings?: string[];
  children: ReactNode;
}) {
  const { t } = useTranslation('solution');
  // 「중복 id」 는 그때 적힌 id 에 붙는다 — id 가 실제로 바뀌면(다른 대상을 골랐거나 이름이 섰거나) 저절로 풀린다.
  const [duplicateFor, setDuplicateFor] = useState<string | null>(null);
  const duplicate = duplicateFor !== null && duplicateFor === idValue;
  const setDuplicate = (on: boolean) => setDuplicateFor(on ? (idValue ?? null) : null);
  return (
    <Stack spacing={0.5} data-testid={testId}>
      <Stack direction="row" alignItems="center" spacing={1} sx={{ minHeight: 32 }}>
        <Typography variant="body2" fontWeight={700} sx={{ flex: 'none' }}>
          {t(`layoutEditor.status.kind.${kind}`)}
        </Typography>
        {count > 1 ? (
          <Typography variant="body2" color="text.secondary" noWrap sx={{ flex: 1 }} data-testid="card-multi-count">
            {t('layoutEditor.properties.multiSelected', { count })}
          </Typography>
        ) : idValue !== undefined && onRename ? (
          <IdField
            value={idValue}
            readOnly={readOnly}
            error={duplicate}
            onCommit={(next) => {
              if (next === idValue) return;
              if (idTaken?.(next)) {
                setDuplicate(true);
                return;
              }
              setDuplicate(false);
              onRename(next);
            }}
          />
        ) : (
          <Typography
            variant="body2"
            color="text.secondary"
            noWrap
            sx={{ flex: 1, fontFamily: 'monospace' }}
            data-testid="card-read-id"
          >
            {readId}
          </Typography>
        )}
        {onDelete && (
          <Tooltip title={t('layoutEditor.properties.delete')}>
            <span>
              <IconButton
                size="small"
                color="error"
                aria-label={t('layoutEditor.properties.delete')}
                disabled={readOnly}
                onClick={onDelete}
                sx={{ width: 28, height: 28 }}
              >
                <DeleteOutlineIcon fontSize="small" />
              </IconButton>
            </span>
          </Tooltip>
        )}
      </Stack>
      {duplicate && (
        <Stack direction="row" alignItems="center" spacing={0.5} sx={{ color: 'error.main' }} data-testid="card-id-duplicate">
          <ErrorOutlineIcon sx={{ fontSize: 14 }} />
          <Typography variant="caption" fontWeight={700} color="inherit">
            {t('layoutEditor.properties.duplicateId')}
          </Typography>
        </Stack>
      )}
      {warnings.map((warning) => (
        <Stack key={warning} direction="row" alignItems="center" spacing={0.5} sx={{ color: 'warning.main' }} data-testid="card-warning">
          <WarningAmberIcon sx={{ fontSize: 14 }} />
          <Typography variant="caption" fontWeight={700} color="inherit">
            {warning}
          </Typography>
        </Stack>
      ))}
      {children}
    </Stack>
  );
}

/** id 입력 — 적는 동안은 초안, Enter · 포커스 이탈에 한 번 반영(빈 값은 버린다). */
function IdField({
  value,
  readOnly,
  error,
  onCommit,
}: {
  value: string;
  readOnly: boolean;
  error: boolean;
  onCommit: (next: string) => void;
}) {
  const { t } = useTranslation('solution');
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    if (draft === null) return;
    const next = draft.trim();
    setDraft(null);
    if (next) onCommit(next);
  };
  return (
    <TextField
      size="small"
      value={draft ?? value}
      disabled={readOnly}
      error={error}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit();
        else if (event.key === 'Escape') setDraft(null);
      }}
      slotProps={{
        htmlInput: { 'aria-label': t('layoutEditor.properties.id'), 'data-testid': 'card-id', sx: { fontFamily: 'monospace', py: 0.5 } },
      }}
      sx={{ flex: 1, minWidth: 0 }}
    />
  );
}

/** 글자 한 칸 — 값 오른쪽 · 키마다 반영(라벨 · 이름은 짧아 초안이 필요 없다). */
function TextValueField({
  value,
  onChange,
  readOnly,
  ariaLabel,
  testId,
  placeholder,
  error,
  mono,
  endAdornment,
}: {
  value: string;
  onChange: (next: string) => void;
  readOnly: boolean;
  ariaLabel: string;
  testId?: string;
  placeholder?: string;
  error?: boolean;
  mono?: boolean;
  endAdornment?: ReactNode;
}) {
  return (
    <TextField
      size="small"
      fullWidth
      value={value}
      disabled={readOnly}
      error={error}
      placeholder={placeholder}
      onChange={(event) => onChange(event.target.value)}
      slotProps={{
        htmlInput: {
          sx: { textAlign: 'right', ...(mono ? { fontFamily: 'monospace' } : {}) },
          'aria-label': ariaLabel,
          'data-testid': testId,
        },
        input: endAdornment ? { endAdornment } : undefined,
      }}
    />
  );
}

/**
 * 「사용」 한 줄 — 켜져 있으면 스위치만, 꺼지면 「사용 안 함」 글자가 선다(꺼짐만 말이 필요하다 ·
 * 색 단독 금지는 꺼짐 쪽에서 지켜진다). 여럿이 갈리면 「여러 값」. 다섯 객체가 같은 조각을 쓴다.
 * `children` = 줄 안에 덧붙는 설명(포트의 개체 값과 다르다는 안내).
 */
export function UseRow({
  checked,
  mixed = false,
  disabled,
  onChange,
  children,
}: {
  checked: boolean;
  mixed?: boolean;
  disabled: boolean;
  onChange: (next: boolean) => void;
  children?: ReactNode;
}) {
  const { t } = useTranslation('solution');
  return (
    <Row label={t('port.use')} testId="use-row">
      {children}
      {mixed ? (
        <Typography variant="caption" color="text.secondary" fontWeight={700}>
          {t('layoutEditor.properties.mixed')}
        </Typography>
      ) : (
        !checked && (
          <Typography variant="caption" fontWeight={700} color="text.secondary">
            {t('port.useOff')}
          </Typography>
        )
      )}
      <Switch
        size="small"
        checked={checked && !mixed}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
        // `role` 을 함께 적는다 — MUI 7 `Switch` 는 입력 슬롯에 `{ role: 'switch' }` 를 넣는데,
        // `inputProps` 는 그 객체에 통째로 덮이고(이름이 사라진다) `slotProps.input` 은 그 객체를
        // 대체한다(role 이 사라진다). 둘 다 e2e 가 스위치를 못 찾아 드러났다.
        slotProps={{ input: { role: 'switch', 'aria-label': t('port.use') } }}
      />
    </Row>
  );
}

/** 「사용」 설계값 편집 — 켜짐은 값을 두지 않는다(없음 = 켜짐 · `Switchable`). 여럿이면 batch. */
function enabledCommands(
  collection: 'zones' | 'nodes' | 'links' | 'equipments',
  items: readonly { id: string; enabled?: boolean }[],
  next: boolean,
): EditorCommand {
  const commands = items.map(
    (item) =>
      // 컬렉션과 항목 타입은 호출부에서 맞다 — 유니언 좁히기용 캐스트(삭제와 같은 관용구).
      ({
        kind: 'edit',
        collection,
        id: item.id,
        before: { enabled: item.enabled },
        after: { enabled: next ? undefined : false },
      }) as EditorCommand,
  );
  return commands.length === 1 ? commands[0] : { kind: 'batch', commands };
}

const ALIGN_ICONS: Record<AlignHow, SvgIconComponent> = {
  left: AlignLeft,
  right: AlignRight,
  top: AlignTop,
  bottom: AlignBottom,
  'distribute-h': DistributeH,
  'distribute-v': DistributeV,
};

/** 「정렬」 행 — 노드 여럿의 카드 머리 바로 아래(질문 D 답). 28×28 아이콘 버튼 여섯. */
function AlignRow({ readOnly, onAlign }: { readOnly: boolean; onAlign: (how: AlignHow) => void }) {
  const { t } = useTranslation('solution');
  return (
    <Row label={t('layoutEditor.properties.align')} testId="align-row">
      <Stack direction="row" spacing={0.5}>
        {ALIGN_HOWS.map((how) => {
          const Icon = ALIGN_ICONS[how];
          const label = t(`layoutEditor.properties.alignHow.${how}`);
          return (
            <Tooltip key={how} title={label}>
              <span>
                <IconButton
                  size="small"
                  aria-label={label}
                  disabled={readOnly}
                  onClick={() => onAlign(how)}
                  sx={{ width: 28, height: 28, border: 1, borderColor: 'divider', borderRadius: 1 }}
                >
                  <Icon sx={{ fontSize: 16 }} />
                </IconButton>
              </span>
            </Tooltip>
          );
        })}
      </Stack>
    </Row>
  );
}

/* ───────────────────────── 노드 ───────────────────────── */

export function NodeCard({
  nodes,
  doc,
  readOnly,
  run,
  onRename,
  idTaken,
  onDelete,
  onSelectPort,
}: {
  nodes: OverlayNode[];
  doc: OverlayDocument;
  readOnly: boolean;
  run: Run;
  onRename: (next: string) => boolean;
  idTaken: (candidate: string) => boolean;
  onDelete: () => void;
  onSelectPort: (portId: string) => void;
}) {
  const { t } = useTranslation('solution');
  const single = nodes.length === 1 ? nodes[0] : null;
  const enabled = commonValue(nodes.map((n) => n.enabled !== false));
  const servicePoint = commonValue(nodes.map((n) => n.service_point === true));
  const setServicePoint = (next: boolean) => {
    const commands = nodes.flatMap((node): EditorCommand[] =>
      (node.service_point === true) === next
        ? []
        : [{ kind: 'edit', collection: 'nodes', id: node.id, before: { service_point: node.service_point }, after: { service_point: next || undefined } }],
    );
    if (commands.length === 0) return;
    run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
  };
  const move = (node: OverlayNode, after: OverlayPose) =>
    run({ kind: 'move', collection: 'nodes', id: node.id, before: node.position, after });

  // 제약 — 하나면 자유 입력이 있는 칩 콤보(목록 밖 값 허용), 여럿이면 후보마다 전부 · 일부 · 없음
  // 세 상태 칩(일부 = 점선). 누르면 전부에 넣거나 전부에서 뺀다.
  const constraintOptions = [...new Set([...NODE_CONSTRAINT_OPTIONS, ...nodes.flatMap((n) => n.constraints)])];
  const constraintLabel = (value: string) => t(`layoutEditor.properties.constraint.${value}`, { defaultValue: value });
  const toggleConstraint = (value: string, on: boolean) => {
    const commands = nodes.flatMap((node): EditorCommand[] => {
      const has = node.constraints.includes(value);
      if (has === on) return [];
      const constraints = on ? [...node.constraints, value] : node.constraints.filter((c) => c !== value);
      return [{ kind: 'edit', collection: 'nodes', id: node.id, before: { constraints: node.constraints }, after: { constraints } }];
    });
    if (commands.length === 0) return;
    run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
  };

  return (
    <CardFrame
      kind="node"
      idValue={single?.id}
      onRename={onRename}
      idTaken={idTaken}
      count={nodes.length}
      onDelete={onDelete}
      readOnly={readOnly}
      testId="node-card"
    >
      {!single && (
        <AlignRow
          readOnly={readOnly}
          onAlign={(how) => {
            const command = alignNodesCommand(nodes, how);
            if (command) run(command);
          }}
        />
      )}
      {single && (
        <>
          <Row label={t('layoutEditor.properties.label')}>
            <TextValueField
              value={single.label ?? ''}
              readOnly={readOnly}
              ariaLabel={t('layoutEditor.properties.label')}
              testId="node-label"
              onChange={(next) =>
                run({
                  kind: 'edit',
                  collection: 'nodes',
                  id: single.id,
                  before: { label: single.label },
                  after: { label: next || undefined },
                })
              }
            />
          </Row>
          <Row label={t('layoutEditor.properties.posX')}>
            <NumberField
              key={`${single.id}-x`}
              value={mmOf(single.position.x)}
              unit="mm"
              readOnly={readOnly}
              testId="node-pos-x"
              ariaLabel={t('layoutEditor.properties.posX')}
              onCommit={(mm) => mm !== null && move(single, { ...single.position, x: metersOf(mm) })}
            />
          </Row>
          <Row label={t('layoutEditor.properties.posY')}>
            <NumberField
              key={`${single.id}-y`}
              value={mmOf(single.position.y)}
              unit="mm"
              readOnly={readOnly}
              testId="node-pos-y"
              ariaLabel={t('layoutEditor.properties.posY')}
              onCommit={(mm) => mm !== null && move(single, { ...single.position, y: metersOf(mm) })}
            />
          </Row>
        </>
      )}
      <Row label={t('layoutEditor.properties.constraints')}>
        {single ? (
          <Autocomplete
            multiple
            freeSolo
            size="small"
            fullWidth
            options={NODE_CONSTRAINT_OPTIONS}
            getOptionLabel={constraintLabel}
            value={single.constraints}
            disabled={readOnly}
            onChange={(_, value) =>
              run({
                kind: 'edit',
                collection: 'nodes',
                id: single.id,
                before: { constraints: single.constraints },
                after: { constraints: [...new Set(value)] },
              })
            }
            renderTags={(value, getTagProps) =>
              value.map((option, index) => (
                <Chip size="small" label={constraintLabel(option)} {...getTagProps({ index })} key={option} />
              ))
            }
            renderInput={(params) => (
              <TextField
                {...params}
                slotProps={{ htmlInput: { ...params.inputProps, 'aria-label': t('layoutEditor.properties.constraints') } }}
              />
            )}
          />
        ) : (
          <Stack direction="row" spacing={0.5} useFlexGap flexWrap="wrap" justifyContent="flex-end">
            {constraintOptions.map((option) => {
              const count = nodes.filter((n) => n.constraints.includes(option)).length;
              const all = count === nodes.length;
              const some = count > 0 && !all;
              return (
                <Chip
                  key={option}
                  size="small"
                  clickable
                  disabled={readOnly}
                  label={constraintLabel(option)}
                  color={all ? 'primary' : 'default'}
                  variant={all ? 'filled' : 'outlined'}
                  aria-pressed={all ? 'true' : some ? 'mixed' : 'false'}
                  onClick={() => toggleConstraint(option, !all)}
                  sx={some ? { borderStyle: 'dashed' } : undefined}
                />
              );
            })}
          </Stack>
        )}
      </Row>
      {/* 정비 · 대기 지점 — 노드가 오버레이 계약 밖에 들고 있던 플래그(#155)를 편집기가
          되돌려 주지 않아 저장 한 번에 사라졌다(TASK-165 S3 왕복 수리). 여럿이면 섞임은 꺼짐으로 보인다. */}
      <Row label={t('layoutEditor.properties.servicePoint')} testId="node-service-point">
        <Tooltip title={t('layoutEditor.properties.servicePointHint')}>
          <Switch
            size="small"
            checked={!servicePoint.mixed && servicePoint.value}
            disabled={readOnly}
            onChange={(event) => setServicePoint(event.target.checked)}
            slotProps={{ input: { role: 'switch', 'aria-label': t('layoutEditor.properties.servicePoint') } }}
          />
        </Tooltip>
      </Row>
      <UseRow
        checked={!enabled.mixed && enabled.value}
        mixed={enabled.mixed}
        disabled={readOnly}
        onChange={(next) => run(enabledCommands('nodes', nodes, next))}
      />
      {/* 노드를 고르면 그 노드에 쌓인 포트가 단 순서로 보인다 — 지도는 개수만 말하고 어느 단인지는
          여기가 말한다(Master #132). */}
      {single && portsOnNode(doc, single.id).length > 0 && (
        <>
          <Divider />
          <Typography variant="caption" color="text.secondary">
            {t('layoutEditor.properties.portsOnNode', { count: portsOnNode(doc, single.id).length })}
          </Typography>
          <Stack spacing={0.5}>
            {portsOnNode(doc, single.id).map((port) => (
              <Button
                key={port.id}
                size="small"
                variant="outlined"
                sx={{ justifyContent: 'flex-start' }}
                onClick={() => onSelectPort(port.id)}
              >
                {port.level === undefined
                  ? (port.label ?? port.id.slice(0, 8))
                  : `${port.level} · ${port.label ?? port.id.slice(0, 8)}`}
              </Button>
            ))}
          </Stack>
        </>
      )}
    </CardFrame>
  );
}

/* ───────────────────────── 링크 ───────────────────────── */


export function LinkCard({
  links,
  doc,
  nodeName,
  readOnly,
  run,
  onRename,
  idTaken,
  onDelete,
  pickEnd,
  onPickEnd,
}: {
  links: OverlayLink[];
  doc: OverlayDocument;
  nodeName: (id: string) => string;
  readOnly: boolean;
  run: Run;
  onRename: (next: string) => boolean;
  idTaken: (candidate: string) => boolean;
  onDelete: () => void;
  /** 「맵에서 집기」가 기다리는 끝 — 다음 노드 클릭이 그 끝이 된다. */
  pickEnd: LinkEnd | null;
  onPickEnd: (end: LinkEnd | null) => void;
}) {
  const { t } = useTranslation('solution');
  const single = links.length === 1 ? links[0] : null;
  const enabled = commonValue(links.map((l) => l.enabled !== false));
  const speed = commonValue(links.map((l) => l.speed_limit ?? null));
  const cost = commonValue(links.map((l) => l.cost ?? null));
  const width = commonValue(links.map((l) => l.width ?? null));

  const setNumber = (key: 'speed_limit' | 'cost' | 'width', next: number | null) => {
    const patch = (value: number | undefined): Partial<OverlayLink> => ({ [key]: value });
    const commands = links.map(
      (link): EditorCommand => ({
        kind: 'edit',
        collection: 'links',
        id: link.id,
        before: patch(link[key]),
        after: patch(next ?? undefined),
      }),
    );
    run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
  };

  const endRow = (end: LinkEnd) => {
    if (!single) return null;
    const other = end === 'from' ? single.to : single.from;
    const pending = pickEnd === end;
    return (
      <Row label={t(`layoutEditor.properties.${end}`)}>
        <TextField
          select
          size="small"
          fullWidth
          value={single[end]}
          disabled={readOnly}
          onChange={(event) =>
            run({
              kind: 'edit',
              collection: 'links',
              id: single.id,
              before: linkEndPatch(end, single[end]),
              after: linkEndPatch(end, event.target.value),
            })
          }
          slotProps={{
            htmlInput: { 'data-testid': `link-${end}` },
            select: { SelectDisplayProps: { 'aria-label': t(`layoutEditor.properties.${end}`) } },
          }}
          sx={COMBO_CHEVRON_LEFT_SX}
        >
          {doc.nodes
            .filter((node) => node.id !== other)
            .map((node) => (
              <MenuItem key={node.id} value={node.id}>
                {nodeName(node.id)}
              </MenuItem>
            ))}
        </TextField>
        <Tooltip title={t('layoutEditor.properties.pickFromMap')}>
          <span>
            <IconButton
              size="small"
              color={pending ? 'primary' : 'default'}
              aria-label={t('layoutEditor.properties.pickFromMap')}
              aria-pressed={pending}
              disabled={readOnly}
              onClick={() => onPickEnd(pending ? null : end)}
              data-testid={`link-pick-${end}`}
              sx={{ width: 28, height: 28, ml: 0.5, border: 1, borderColor: pending ? 'primary.main' : 'divider', borderRadius: 1 }}
            >
              <MyLocationIcon sx={{ fontSize: 16 }} />
            </IconButton>
          </span>
        </Tooltip>
      </Row>
    );
  };

  return (
    <CardFrame
      kind="link"
      idValue={single?.id}
      onRename={onRename}
      idTaken={idTaken}
      count={links.length}
      onDelete={onDelete}
      readOnly={readOnly}
      testId="link-card"
    >
      {endRow('from')}
      {endRow('to')}
      <Row label={t('layoutEditor.properties.speedLimit')}>
        <NumberField
          key={`${links.map((l) => l.id).join('|')}-speed`}
          value={speed.mixed ? null : speed.value}
          placeholder={speed.mixed ? t('layoutEditor.properties.mixed') : undefined}
          unit="m/s"
          min={0}
          readOnly={readOnly}
          testId="link-speed-limit"
          ariaLabel={t('layoutEditor.properties.speedLimit')}
          onCommit={(next) => setNumber('speed_limit', next)}
        />
      </Row>
      <Row label={t('layoutEditor.properties.cost')}>
        <NumberField
          key={`${links.map((l) => l.id).join('|')}-cost`}
          value={cost.mixed ? null : cost.value}
          placeholder={cost.mixed ? t('layoutEditor.properties.mixed') : undefined}
          min={0}
          readOnly={readOnly}
          testId="link-cost"
          ariaLabel={t('layoutEditor.properties.cost')}
          onCommit={(next) => setNumber('cost', next)}
        />
      </Row>
      {/* 잰 차선 폭 — 비우면 승격 게이트가 배경 벽에서 잰다(TASK-165 S2 · Master #209). */}
      <Row label={t('layoutEditor.properties.width')}>
        <NumberField
          key={`${links.map((l) => l.id).join('|')}-width`}
          value={width.mixed ? null : width.value}
          placeholder={width.mixed ? t('layoutEditor.properties.mixed') : t('layoutEditor.properties.widthAuto')}
          unit="m"
          min={0}
          readOnly={readOnly}
          testId="link-width"
          ariaLabel={t('layoutEditor.properties.width')}
          onCommit={(next) => setNumber('width', next)}
        />
      </Row>
      <UseRow
        checked={!enabled.mixed && enabled.value}
        mixed={enabled.mixed}
        disabled={readOnly}
        onChange={(next) => run(enabledCommands('links', links, next))}
      />
    </CardFrame>
  );
}

/* ───────────────────────── 영역 ───────────────────────── */

export function ZoneCard({
  zones,
  readOnly,
  run,
  onRename,
  idTaken,
  onDelete,
}: {
  zones: OverlayZone[];
  readOnly: boolean;
  run: Run;
  onRename: (next: string) => boolean;
  idTaken: (candidate: string) => boolean;
  onDelete: () => void;
}) {
  const { t } = useTranslation('solution');
  const single = zones.length === 1 ? zones[0] : null;
  const enabled = commonValue(zones.map((z) => z.enabled !== false));
  const taxonomy = commonValue(zones.map((z) => z.taxonomy));

  return (
    <CardFrame
      kind="zone"
      idValue={single?.id}
      onRename={onRename}
      idTaken={idTaken}
      count={zones.length}
      onDelete={onDelete}
      readOnly={readOnly}
      testId="zone-card"
    >
      {single && (
        <Row label={t('layoutEditor.properties.name')}>
          <TextValueField
            value={single.name}
            readOnly={readOnly}
            ariaLabel={t('layoutEditor.properties.name')}
            testId="zone-name"
            onChange={(next) =>
              run({ kind: 'edit', collection: 'zones', id: single.id, before: { name: single.name }, after: { name: next } })
            }
          />
        </Row>
      )}
      <Row label={t('layoutEditor.properties.taxonomy')}>
        <TextField
          select
          size="small"
          fullWidth
          value={taxonomy.mixed ? '' : taxonomy.value}
          disabled={readOnly}
          onChange={(event) => {
            const next = event.target.value as ZoneTaxonomy;
            const commands = zones.map(
              (zone): EditorCommand => ({
                kind: 'edit',
                collection: 'zones',
                id: zone.id,
                before: { taxonomy: zone.taxonomy },
                after: { taxonomy: next },
              }),
            );
            run(commands.length === 1 ? commands[0] : { kind: 'batch', commands });
          }}
          slotProps={{
            htmlInput: { 'data-testid': 'zone-taxonomy' },
            select: {
              // 접근 이름은 콤보 역할의 div 에 — 숨은 native input 에 두면 이름이 둘이 된다.
              SelectDisplayProps: { 'aria-label': t('layoutEditor.properties.taxonomy') },
              displayEmpty: true,
              renderValue: (value) =>
                value ? t(`layoutEditor.taxonomy.${value as ZoneTaxonomy}`) : t('layoutEditor.properties.mixed'),
            },
          }}
          sx={COMBO_CHEVRON_LEFT_SX}
        >
          {ZONE_TAXONOMY.map((value) => (
            <MenuItem key={value} value={value}>
              {t(`layoutEditor.taxonomy.${value}`)}
            </MenuItem>
          ))}
        </TextField>
      </Row>
      {single && (
        <Row label={t('layoutEditor.properties.vertices')}>
          <CardValue>{String(single.polygon.length)}</CardValue>
        </Row>
      )}
      <UseRow
        checked={!enabled.mixed && enabled.value}
        mixed={enabled.mixed}
        disabled={readOnly}
        onChange={(next) => run(enabledCommands('zones', zones, next))}
      />
    </CardFrame>
  );
}

/* ───────────────────────── 포트 ───────────────────────── */

export function PortCard({
  port,
  doc,
  readOnly,
  run,
  nodeName,
  equipmentName,
  ownerMedium,
  protocolText,
  timeoutRows,
  onDelete,
}: {
  port: OverlayPort;
  doc: OverlayDocument;
  readOnly: boolean;
  run: Run;
  nodeName: (id: string) => string;
  equipmentName: (equipId: string | undefined) => string;
  ownerMedium: string | undefined;
  protocolText: string;
  timeoutRows: StageTimeout[];
  /** 물리만 있는 포트(옛 오버레이)만 지운다 — 개체 포트는 배치와 함께 간다. */
  onDelete: () => void;
}) {
  const { t } = useTranslation('solution');
  const unit = isUnitPort(port);
  const setCount = timeoutRows.filter((row) => row.current !== undefined).length;
  // 경고 = 지금 이 순간의 문제만(규칙 4): 켜진 포트에 접점이 없다 · 물리 포트에 소유 설비가 없다.
  const warnings = [
    ...(!port.node_id && port.enabled !== false ? [t('layoutEditor.properties.contactNodeMissing')] : []),
    ...(!unit && !port.equip_id ? [t('layoutEditor.properties.portOwnerMissingShort')] : []),
  ];

  const commIdRow = (
    <Row label={t('layoutEditor.properties.portCommId')}>
      <TextValueField
        value={port.comm_id ?? ''}
        readOnly={readOnly}
        error={!port.comm_id}
        mono
        placeholder={t('layoutEditor.properties.portCommIdPlaceholder')}
        ariaLabel={t('layoutEditor.properties.portCommId')}
        testId="port-comm-id"
        endAdornment={
          <Tooltip title={t('layoutEditor.properties.portCommIdHint')}>
            <InfoIcon fontSize="small" color="disabled" aria-label={t('layoutEditor.properties.portCommIdHint')} />
          </Tooltip>
        }
        onChange={(next) =>
          run({
            kind: 'edit',
            collection: 'ports',
            id: port.id,
            before: { comm_id: port.comm_id },
            after: { comm_id: next.trim() || undefined },
          })
        }
      />
    </Row>
  );

  return (
    <CardFrame
      kind="port"
      readId={
        <span data-testid="port-unit-card">
          {unit ? port.equipment_port_id : (port.label ?? port.id.slice(0, 8))}
          {unit && port.label ? ` · ${port.label}` : ''}
          {port.level === undefined ? '' : ` · ${port.level}`}
        </span>
      }
      onDelete={unit ? undefined : onDelete}
      readOnly={readOnly}
      testId="port-card"
      warnings={warnings}
    >
      {unit ? (
        <>
          {/* 개체 값 — 저장처는 설비 개체다(ADR-066 결정 5). 오프셋 · 통신 ID 는 여기서도 고치고
              편집기 「저장」 때 개체에 함께 쓴다(디자인 4차 M2 · Master #201). 나머지는 읽기다. */}
          <Row label={t('layoutEditor.properties.portOwner')}>
            <CardValue>{equipmentName(port.equip_id)}</CardValue>
          </Row>
          <Row label={t('port.direction')}>
            <CardValue>{t(`port.directionOption.${directionOf(port.direction)}`)}</CardValue>
          </Row>
          <PortOffsetField
            layout="stacked"
            labelWidth={LABEL}
            value={port.offset ?? null}
            disabled={readOnly}
            onChange={(next) =>
              run({
                kind: 'edit',
                collection: 'ports',
                id: port.id,
                before: { offset: port.offset },
                after: { offset: next ?? undefined },
              })
            }
          />
          <Row label={t('port.protocol')}>
            <CardValue>{protocolText}</CardValue>
          </Row>
          {/* 통신 ID 는 RF 규약에서만 뜻이 있다 — IR 은 마주봄이 주소다(규칙 24). */}
          {ownerMedium === 'RF' && commIdRow}
          {timeoutRows.length > 0 && (
            <>
              <Row label={t('port.timeout')}>
                <CardValue>{setCount > 0 ? t('port.timeoutSetCount', { count: setCount }) : t('port.timeoutDefault')}</CardValue>
              </Row>
              {timeoutRows
                .filter((row) => row.current !== undefined)
                .map((row) => (
                  <Row key={row.index} label={<Box sx={{ pl: 1.5 }}>{row.name}</Box>}>
                    <CardValue dim={false}>{`${row.current}s`}</CardValue>
                  </Row>
                ))}
            </>
          )}
          {/* 여기부터 이 도면의 값 — 개체 값과 절 머리 한 낱말로 가른다(디자인 4차 질문 A). */}
          <Divider />
          <Typography variant="caption" fontWeight={700} color="text.secondary">
            {t('layoutEditor.properties.thisLayout')}
          </Typography>
        </>
      ) : (
        <>
          {/* 물리만 있는 포트(옛 오버레이) — 개체가 없으니 값의 주인이 이 배치다. */}
          <Row label={t('layoutEditor.properties.name')}>
            <TextValueField
              value={port.label ?? ''}
              readOnly={readOnly}
              ariaLabel={t('layoutEditor.properties.name')}
              onChange={(next) =>
                run({ kind: 'edit', collection: 'ports', id: port.id, before: { label: port.label }, after: { label: next || undefined } })
              }
            />
          </Row>
          <Row label={t('layoutEditor.properties.level')}>
            <NumberField
              value={port.level ?? null}
              readOnly={readOnly}
              ariaLabel={t('layoutEditor.properties.level')}
              onCommit={(next) =>
                run({
                  kind: 'edit',
                  collection: 'ports',
                  id: port.id,
                  before: { level: port.level },
                  after: { level: next === null ? undefined : Math.trunc(next) },
                })
              }
            />
          </Row>
          {/* 소유 설비 — "어느 설비의 몇 번 포트"의 앞부분(ADR-060 Slice 2). 후보는 같은 오버레이의
              설비 배치이고 각 행이 포트 개수를 함께 든다. 비우면 물리만 있는 포트로 저장된다(D2). */}
          <Row label={t('layoutEditor.properties.portOwner')}>
            <Tooltip title={port.equip_id ? t('layoutEditor.properties.portOwnerHint') : t('layoutEditor.properties.portOwnerMissing')}>
              <TextField
                select
                size="small"
                fullWidth
                value={port.equip_id && doc.equipments.some((e) => e.id === port.equip_id) ? port.equip_id : ''}
                disabled={readOnly}
                error={!port.equip_id}
                slotProps={{
                  htmlInput: { 'data-testid': 'port-owner-select' },
                  select: { displayEmpty: true, SelectDisplayProps: { 'aria-label': t('layoutEditor.properties.portOwner') } },
                }}
                onChange={(event) =>
                  run({
                    kind: 'edit',
                    collection: 'ports',
                    id: port.id,
                    before: { equip_id: port.equip_id },
                    after: { equip_id: event.target.value || undefined },
                  })
                }
                sx={COMBO_CHEVRON_LEFT_SX}
              >
                <MenuItem value="">
                  <em>{t('layoutEditor.properties.portOwnerNone')}</em>
                </MenuItem>
                {doc.equipments.map((equipment) => (
                  <MenuItem key={equipment.id} value={equipment.id}>
                    {t('layoutEditor.properties.portOwnerOption', {
                      name: equipment.label ?? equipment.type_name ?? equipment.equipment_type,
                      count: doc.ports.filter((p) => p.equip_id === equipment.id).length,
                    })}
                  </MenuItem>
                ))}
              </TextField>
            </Tooltip>
          </Row>
          {ownerMedium === 'RF' && commIdRow}
          {/* 방향은 물리 전용 포트만 여기서 정한다 — 개체 포트의 방향은 설비 기준정보가 든다
              (ADR-066 Amendment 4 결정 20). */}
          <Row label={t('port.direction')}>
            <PortDirectionField
              value={port.direction}
              disabled={readOnly}
              fullWidth
              bare
              onChange={(next) =>
                run({
                  kind: 'edit',
                  collection: 'ports',
                  id: port.id,
                  // `Both` 는 캐노니컬 기본이라 오버레이에 남기지 않는다(빈 값 = 양방향).
                  before: { direction: port.direction },
                  after: { direction: next ?? undefined },
                })
              }
            />
          </Row>
        </>
      )}
      {/* 접점 노드 — 개체 포트는 노드 없이 따라오므로 여기서 정한다(ADR-066 Amendment 2 · 시안 C ⑫:
          타이핑 검색 · 항목 = 노드 id 만). 비우면 트레이(접점 없음)이고, 켜진 포트의 접점 누락은
          승격 게이트가 거른다. */}
      <Row label={t('layoutEditor.properties.contactNode')}>
        <Autocomplete
          size="small"
          fullWidth
          options={doc.nodes.map((node) => node.id)}
          getOptionLabel={(id) => nodeName(id)}
          value={port.node_id && doc.nodes.some((n) => n.id === port.node_id) ? port.node_id : null}
          disabled={readOnly}
          onChange={(_, next) =>
            run({ kind: 'edit', collection: 'ports', id: port.id, before: { node_id: port.node_id }, after: { node_id: next ?? undefined } })
          }
          renderInput={(params) => (
            <TextField
              {...params}
              error={!port.node_id && port.enabled !== false}
              placeholder={t('layoutEditor.properties.contactNodeNone')}
              slotProps={{
                htmlInput: {
                  ...params.inputProps,
                  'aria-label': t('layoutEditor.properties.contactNode'),
                  'data-testid': 'port-contact-node',
                  sx: { textAlign: 'right' },
                },
              }}
            />
          )}
        />
      </Row>
      {/* 「사용」 = 이 배치가 덮는 값(ADR-066 Amendment 3 결정 16·17). 실효값 = 배치 ?? 개체 설계값이고,
          개체와 같은 값으로 되돌리면 오버라이드 자체를 걷는다 — 같은 값을 굳혀 두면 나중에 개체가
          바뀌어도 따라가지 않는다. */}
      <UseRow
        checked={portEnabled(port)}
        disabled={readOnly}
        onChange={(next) => {
          const unitValue = port.equipment_enabled ?? true;
          run({
            kind: 'edit',
            collection: 'ports',
            id: port.id,
            before: { enabled: port.enabled },
            after: { enabled: next === unitValue ? undefined : next },
          });
        }}
      >
        {/* 개체 값과 다를 때만 그 사실과 되돌리는 길을 보인다(Amendment 3 파급). */}
        {port.enabled !== undefined && unit && (
          <>
            <Typography variant="caption" color="warning.main" fontWeight={700}>
              {t('port.useOverride', { unit: t(port.equipment_enabled === false ? 'port.useOff' : 'port.useOn') })}
            </Typography>
            <Button
              size="small"
              variant="text"
              disabled={readOnly}
              sx={{ minWidth: 0, px: 0.5 }}
              onClick={() =>
                run({ kind: 'edit', collection: 'ports', id: port.id, before: { enabled: port.enabled }, after: { enabled: undefined } })
              }
            >
              {t('port.useRevert')}
            </Button>
          </>
        )}
      </UseRow>
    </CardFrame>
  );
}

/* ───────────────────────── 설비 ───────────────────────── */

export function EquipmentCard({
  equipment,
  doc,
  readOnly,
  run,
  equipmentTypes,
  unitGeometry,
  portFilter,
  onPortFilter,
  nodeName,
  onSelectPort,
  onDelete,
}: {
  equipment: OverlayEquipment;
  doc: OverlayDocument;
  readOnly: boolean;
  run: Run;
  /** 옛 오버레이(IR 유래)의 종류 목록 — 목록 밖 저장값도 원문 유지(058C 규칙). */
  equipmentTypes: readonly string[];
  unitGeometry: Map<string, CellArray>;
  portFilter: 'all' | 'noContact';
  onPortFilter: (next: 'all' | 'noContact') => void;
  nodeName: (id: string) => string;
  onSelectPort: (portId: string) => void;
  onDelete: () => void;
}) {
  const { t } = useTranslation('solution');
  const unitRef = !!equipment.equipment_id;
  const move = (after: OverlayPose) =>
    run({ kind: 'move', collection: 'equipments', id: equipment.id, before: equipment.pose, after });
  const typeText = equipment.type_is_system
    ? t('layoutEditor.properties.instanceGeneric')
    : (equipment.type_name ?? '');

  const unitPorts = doc.ports.filter((p) => p.equip_id === equipment.id && isUnitPort(p));
  const unplaced = unitPorts.filter((p) => !p.node_id && p.enabled !== false);
  const shown = portFilter === 'noContact' ? unplaced : unitPorts;
  const keyOf = (p: OverlayPort) => p.equipment_port_id ?? p.id;

  return (
    // 머리에 드는 것은 **고칠 수 있는 id** 다(M16 한 틀). 설비 개체의 id 는 기준정보가
    // 소유하므로(ADR-062) 여기서 고치지 않고, 읽기 값이라 속성 행으로 내려간다 —
    // 아래 「이름」 행이 같은 값을 이미 든다(🧭 2026-09-20 답 3). 노드 · 링크 · 영역은
    // id 를 그 자리에서 고치므로 머리에 남는다.
    <CardFrame kind="equipment" onDelete={onDelete} readOnly={readOnly} testId="equipment-card">
      {unitRef ? (
        <>
          {/* 개체 참조 배치 — 이름 · 타입 · 속성은 기준정보 소유(읽기 전용). */}
          <Row label={t('layoutEditor.properties.name')}>
            <CardValue>{equipment.label ?? '—'}</CardValue>
          </Row>
          <Row label={t('layoutEditor.properties.equipmentType')}>
            <CardValue>{`${typeText} · ${equipment.equipment_type}`}</CardValue>
          </Row>
          <Row label={t('layoutEditor.properties.masterData')}>
            <Button
              component={RouterLink}
              to="/master/equipments"
              size="small"
              variant="text"
              sx={{ textTransform: 'none', minWidth: 0, px: 0.5 }}
            >
              {t('layoutEditor.properties.instanceOpen')}
            </Button>
          </Row>
        </>
      ) : (
        <>
          {/* 옛 오버레이(IR 유래) — 종류 문자열만 있는 배치. 이행기 동안 예전 편집을 유지한다. */}
          <Row label={t('layoutEditor.properties.name')}>
            <TextValueField
              value={equipment.label ?? ''}
              readOnly={readOnly}
              ariaLabel={t('layoutEditor.properties.name')}
              onChange={(next) =>
                run({
                  kind: 'edit',
                  collection: 'equipments',
                  id: equipment.id,
                  before: { label: equipment.label },
                  after: { label: next || undefined },
                })
              }
            />
          </Row>
          <Row label={t('layoutEditor.properties.equipmentType')}>
            <TextField
              select
              size="small"
              fullWidth
              value={equipment.equipment_type}
              disabled={readOnly}
              slotProps={{ select: { SelectDisplayProps: { 'aria-label': t('layoutEditor.properties.equipmentType') } } }}
              onChange={(event) =>
                run({
                  kind: 'edit',
                  collection: 'equipments',
                  id: equipment.id,
                  before: { equipment_type: equipment.equipment_type },
                  after: { equipment_type: event.target.value },
                })
              }
              sx={COMBO_CHEVRON_LEFT_SX}
            >
              {[...new Set([...equipmentTypes, equipment.equipment_type])].map((value) => (
                <MenuItem key={value} value={value}>
                  {value}
                </MenuItem>
              ))}
            </TextField>
          </Row>
        </>
      )}
      {/* 위치는 칸마다 한 줄 · 각각 입력 — 한 문자열로 합치면 사람이 규칙대로 적지 않는다. 단위는 태그가 든다. */}
      <Row label={t('layoutEditor.properties.posX')}>
        <NumberField
          key={`${equipment.id}-x`}
          value={mmOf(equipment.pose.x)}
          unit="mm"
          readOnly={readOnly}
          testId="equipment-pos-x"
          ariaLabel={t('layoutEditor.properties.posX')}
          onCommit={(mm) => mm !== null && move({ ...equipment.pose, x: metersOf(mm) })}
        />
      </Row>
      <Row label={t('layoutEditor.properties.posY')}>
        <NumberField
          key={`${equipment.id}-y`}
          value={mmOf(equipment.pose.y)}
          unit="mm"
          readOnly={readOnly}
          testId="equipment-pos-y"
          ariaLabel={t('layoutEditor.properties.posY')}
          onCommit={(mm) => mm !== null && move({ ...equipment.pose, y: metersOf(mm) })}
        />
      </Row>
      <Row label={t('layoutEditor.properties.theta')}>
        <NumberField
          key={`${equipment.id}-theta`}
          value={degOf(equipment.pose.theta)}
          unit="°"
          readOnly={readOnly}
          testId="equipment-pos-theta"
          ariaLabel={t('layoutEditor.properties.theta')}
          onCommit={(deg) => deg !== null && move({ ...equipment.pose, theta: radOf(deg) })}
        />
      </Row>
      <UseRow
        checked={equipment.enabled !== false}
        disabled={readOnly}
        onChange={(next) => run(enabledCommands('equipments', [equipment], next))}
      />
      {/* 이 개체의 포트(참조) — 편집기가 정하는 것은 **접점 노드와 「사용」 둘**이다(ADR-066 Amendment 4
          결정 22). 칸을 누르면 그 포트가 선택된다. 칩은 배선에 쓰는 둘만 남았다(전체 · 접점 없음). */}
      {unitRef && unitPorts.length > 0 && (
        <>
          <Divider />
          <Stack direction="row" spacing={0.5} alignItems="center">
            <Chip
              size="small"
              clickable
              label={t('layoutEditor.properties.portFilterAll', { count: unitPorts.length })}
              color={portFilter === 'all' ? 'primary' : 'default'}
              variant={portFilter === 'all' ? 'filled' : 'outlined'}
              onClick={() => onPortFilter('all')}
            />
            <Chip
              size="small"
              clickable
              label={t('layoutEditor.properties.unitPortsUnplaced', { count: unplaced.length })}
              color={portFilter === 'noContact' ? 'warning' : 'default'}
              variant={portFilter === 'noContact' ? 'filled' : 'outlined'}
              onClick={() => onPortFilter('noContact')}
              data-testid="unit-ports-no-contact"
            />
          </Stack>
          {/* 표시는 타입 추가 · 설비 속성과 같은 조각이다(디자인 4차 M1 · M4) — 셀 구조 타입이면 격자,
              아니면 행 목록이고 꼬리가 접점 노드를 든다. 격자는 칸을 뺄 수 없으므로 필터에 걸리지 않은
              칸은 흐리게 선다. */}
          <PortLayout
            geometry={
              (equipment.equipment_id && unitGeometry.get(equipment.equipment_id)) || listGeometryOf(unitPorts.map(keyOf))
            }
            viewOf={(key) => {
              const port = unitPorts.find((p) => keyOf(p) === key);
              return port
                ? { label: port.label, enabled: portEnabled(port), direction: directionOf(port.direction), offset: port.offset }
                : undefined;
            }}
            // 여기서 고르기는 **이동**이다 — 칸을 누르면 그 포트 카드로 간다. 그래서 고른
            // 것을 들지 않고(늘 빈 배열), 여러 개가 와도 첫 칸으로 간다.
            selectedIds={[]}
            onSelectionChange={(keys) => {
              const port = unitPorts.find((p) => keyOf(p) === keys[0]);
              if (port) onSelectPort(port.id);
            }}
            tailOf={(key) => {
              const port = unitPorts.find((p) => keyOf(p) === key);
              if (!port) return null;
              return (
                <Typography variant="caption" color={port.node_id ? 'text.secondary' : 'warning.main'}>
                  {port.node_id ? nodeName(port.node_id) : t('layoutEditor.properties.contactNodeNone')}
                </Typography>
              );
            }}
            dimOf={(key) => !shown.some((p) => keyOf(p) === key)}
            testId="equipment-unit-ports"
          />
        </>
      )}
    </CardFrame>
  );
}
