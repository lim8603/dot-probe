import { useCallback, useEffect, useMemo, useRef, useState, type FormEventHandler, type ReactElement } from 'react';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Chip,
  CircularProgress,
  Link,
  Menu,
  MenuItem,
  Stack,
  Tab,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Tabs,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { Add as AddIcon, ArrowBack as ArrowBackIcon, Edit as EditIcon, Lock as LockOutlinedIcon, PlayArrow as PlayArrowIcon, Stop as StopIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { useNavigate, useParams } from 'react-router-dom';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../../features/ui/uiSlice';
import { apiClient, buildPageQuery, type ApiResponse } from '../../api/client';
import { ApiError, type Paged } from '../../api/types';
import { type components } from '../../api/types';
import { asStringArray } from '../master/capabilityList';
import { narrowByOrganization } from '../master/organizationScope';
import { usePermission } from '../auth/usePermission';
import PromotionGatePanel from './PromotionGatePanel';
import VersionLineagePanel from './VersionLineagePanel';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { isRunning, lifecycleChip, robotCountOf, shortHash, stateLabelKey } from './solutionMeta';
import EditToggleBar from '../../components/master/EditToggleBar';
import { formatDate, formatDateTime } from '../../lib/dateFormat';
import { useOrganizationLabel, useOrganizations } from '../master/useOrganizations';
import { RunModeSegment, SimulatorSelect } from './RunModeFields';
import { type SwInstanceRow, runModeOf, simulatorName, useSimulatorCandidates } from './runMode';
import { downloadBlob, fileNameSafe } from '../../components/master/downloadFile';
import { originLabel } from '../../components/master/versionRows';
import { originOf } from '../master/mapVersionJobs';

const SHEET_FORMATS = ['json', 'csv', 'xlsx'] as const;
type SheetFormat = (typeof SHEET_FORMATS)[number];

/**
 * 헤더 액션 한 칸 — `reason` 이 있으면 툴팁으로 말한다(#195 D8: 잠긴 버튼의 사유는 그 자리에).
 * MUI Tooltip 은 잠긴 버튼에 이벤트가 안 닿으므로 `span` 으로 감싼다. `asHint` 는 잠기지 않은 버튼의 보조 설명.
 */
function HeaderAction({ reason, asHint, children }: { reason: string | null; asHint?: boolean; children: ReactElement }) {
  if (!reason) return children;
  return (
    <Tooltip title={reason} placement="bottom" describeChild={asHint}>
      <span style={{ display: 'inline-flex' }}>{children}</span>
    </Tooltip>
  );
}
import { useMapVersion, useMapVersions } from './useMapVersions';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { type Protocol } from '../master/useProtocols';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';

type Solution = components['schemas']['Solution'];
type UpdateSolution = components['schemas']['UpdateSolution'];
type BackgroundMap = components['schemas']['Map'];
type SwPackage = components['schemas']['SwPackage'];
type RobotModel = components['schemas']['RobotModel'];
type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type JobTemplate = components['schemas']['JobTemplate'];
type Payload = components['schemas']['Payload'];
type RobotUnit = components['schemas']['RobotInstance'];
type AuditEntry = components['schemas']['AuditEntry'];

/**
 * 상세 탭 — 승격 게이트가 여기 산다 (Master #198). 다이얼로그였을 때는 창을 열기
 * 전까지 「이 솔루션이 올라갈 수 있는 상태인가」를 알 수 없었다.
 */
type TabKey = 'composition' | 'robots' | 'policies' | 'gate' | 'history';

/**
 * 로봇 배정 행 — 모델 하나 + 그 모델의 로봇 개체 id 들. 초안 · 라이브 · 실행 모드와
 * 상관없이 한 모양이다(ADR-073 — 시뮬레이션과 실물은 접속 주소만 다르다).
 */
interface AssignmentRow {
  model_id: string;
  instances: string[];
}

/**
 * 「편집」 토글의 초안 — 카드 안에서 고치는 값 전부(규칙 13). 탭을 오가도 남고, 「저장」이 한 번에 보낸다.
 * 정책은 적는 동안 글자 그대로 든다(저장 때 JSON 으로 읽는다).
 */
interface EditDraft {
  sim_order_sw_instance_id: string;
  sim_robot_sw_instance_id: string;
  sw_package_ids: string[];
  work_instruction_ids: string[];
  job_template_ids: string[];
  payload_ids: string[];
  robot_assignments: AssignmentRow[];
  policy: string;
}

function draftOf(solution: Solution): EditDraft {
  return {
    sim_order_sw_instance_id: solution.sim_order_sw_instance_id ?? '',
    sim_robot_sw_instance_id: solution.sim_robot_sw_instance_id ?? '',
    sw_package_ids: asStringArray(solution.sw_package_ids),
    work_instruction_ids: asStringArray(solution.work_instruction_ids),
    job_template_ids: asStringArray(solution.job_template_ids),
    payload_ids: asStringArray(solution.payload_ids),
    robot_assignments: parseAssignments(solution.robot_assignments),
    policy: JSON.stringify(solution.policy_json ?? {}, null, 2),
  };
}

function parseAssignments(value: unknown): AssignmentRow[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (typeof item !== 'object' || item === null) return [];
    const row = item as Record<string, unknown>;
    if (typeof row.model_id !== 'string' || !Array.isArray(row.instances)) return [];
    return [
      {
        model_id: row.model_id,
        instances: row.instances.filter((v): v is string => typeof v === 'string'),
      },
    ];
  });
}


/**
 * 솔루션 상세 — 탭 레이아웃 아키타입 (TASK-058E, J5 시안 / ui_spec §3.1.2 상세 행).
 *
 * 헤더 밴드 = 이름 + 승격 축 배지 + 실행 축 칩(Live만) + 배경 핀(@해시) + 액션.
 * lifecycle 문법: Draft = 편집+승격 / Live = 운영 액션+정의 잠금(복사 후 수정,
 * 로봇 배정만 예외) / Retired = 전부 읽기 전용 + 재활성화(롤백 = 재승격).
 * "배경 업데이트"(명시적 재핀)는 도메인 규칙(ADR-020 Live 불변)에 따라 Draft
 * 전용으로 렌더한다 — J5 시안의 Live 노출은 도메인 규칙이 우선한다(#092).
 */
export default function SolutionDetailView({ onChanged }: { onChanged?: () => void }) {
  const { id = '' } = useParams();
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const navigate = useNavigate();
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  // start/stop 은 운영 액션 — Manager 도 허용(솔루션 편집 불가여도). 서버
  // require_solution_operate 와 1:1 (#101 Sage: canWrite 게이팅이 미러 깨짐).
  const canOperate = usePermission('solution:operate');
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const canPromote = usePermission('solution:promote');

  const [solution, setSolution] = useState<Solution | null>(null);
  const [etag, setEtag] = useState<string | null>(null);
  const [map, setMap] = useState<BackgroundMap | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  /**
   * 고른 탭 — **어느 솔루션의** 선택인지 함께 든다. 복사는 이 화면에 머문 채 새 솔루션의
   * 주소로 넘어가므로(`/solutions/:id` 그대로), 선택만 들고 있으면 다른 개체가 남의 탭에서
   * 열린다(#198 e2e 실측: 복사본이 게이트 탭에서 떠 구성 탭 값이 없었다). 효과로 되돌리지
   * 않고 렌더에서 가리는 것이 이 프로젝트 관용구다(set-state-in-effect 회피).
   */
  const [tabPick, setTabPick] = useState<{ id: string; tab: TabKey }>({ id, tab: 'composition' });
  const tab: TabKey = tabPick.id === id ? tabPick.tab : 'composition';
  const setTab = useCallback((next: TabKey) => setTabPick({ id, tab: next }), [id]);
  const [busy, setBusy] = useState(false);

  const [lineageOpen, setLineageOpen] = useState(false);
  const [repinOpen, setRepinOpen] = useState(false);
  const [sheetAnchor, setSheetAnchor] = useState<HTMLElement | null>(null);
  const [sheetBusy, setSheetBusy] = useState(false);
  // 「편집」 초안 — 탭 선택처럼 **어느 솔루션의** 초안인지 함께 든다(복사 뒤 새 주소에서 남의 초안이 뜨지 않게).
  const [edit, setEdit] = useState<{ id: string; draft: EditDraft; policyError: string | null } | null>(null);
  const draft = edit?.id === id ? edit.draft : null;
  const policyError = edit?.id === id ? edit.policyError : null;
  const patchDraft = useCallback(
    (patch: Partial<EditDraft>) =>
      setEdit((prev) => (prev ? { ...prev, draft: { ...prev.draft, ...patch }, policyError: null } : prev)),
    [],
  );

  // 연동 참조표(TASK-178 S0 ③ · #195 D9 초안도) — 서버 바이트를 그대로 파일로. 이름은 솔루션 이름을 따른다.
  const exportSheet = useCallback(
    async (format: SheetFormat) => {
      if (!solution) return;
      setSheetAnchor(null);
      setSheetBusy(true);
      try {
        const blob = await apiClient.getBlob(
          `/solutions/${solution.id}/reference-sheet?format=${format}`,
        );
        downloadBlob(`reference-sheet-${fileNameSafe(solution.name)}.${format}`, blob);
      } catch (e) {
        dispatch(
          notificationEnqueued(e instanceof ApiError ? e.message : t('detail.referenceSheetFailed'), 'error'),
        );
      } finally {
        setSheetBusy(false);
      }
    },
    [solution, dispatch, t],
  );

  const toast = useCallback(
    (message: string, severity: 'success' | 'error' | 'warning') =>
      dispatch(notificationEnqueued(message, severity)),
    [dispatch],
  );

  // 라우트가 바뀐 뒤(예: 복사 → 새 상세로 이동) 지연 도착한 구 응답이 새
  // 화면을 덮지 않도록, load 는 자신이 뜬 시점의 id 가 여전히 현재일 때만
  // 상태를 반영한다.
  const idRef = useRef(id);
  useEffect(() => {
    idRef.current = id;
  }, [id]);

  const load = useCallback(async () => {
    try {
      const { data, etag: nextEtag } = await apiClient.getWithMeta<Solution>(`/solutions/${id}`);
      if (idRef.current !== id) return null;
      setSolution(data);
      setEtag(nextEtag);
      setLoadError(null);
      return data;
    } catch (error) {
      if (idRef.current === id) {
        setLoadError(error instanceof Error ? error.message : String(error));
      }
      return null;
    }
  }, [id]);

  useEffect(() => {
    void load().then((data) => {
      if (!data) return;
      void apiClient
        .get<BackgroundMap>(`/maps/${data.map_id}`)
        .then(setMap)
        .catch(() => {
          /* 배경 이름은 보조 표기 — 해시만으로도 성립 */
        });
    });
  }, [load]);

  // 탭 사전(소프트웨어·로봇 모델)은 해당 탭 첫 활성화 때 로드하고, 성공하면
  // 상세 수명 동안 재사용한다 — 탭 전환 리마운트마다 재조회하지 않는다(#092
  // 리뷰 백로그). 실패는 null 로 남겨 탭 재진입 때 재시도한다 — 1회 실패가
  // 세션 내내 빈 사전으로 굳지 않게(구 per-tab 자가회복 보존, #093 Sage 리뷰).
  // 로봇 모델은 로봇 탭 전용이라 미방문 시 조회 자체가 없다.
  const [swPackages, setSwPackages] = useState<SwPackage[] | null>(null);
  // 규약 사전 — 「규약 핀」 행이 id 를 이름으로 읽는다 (ADR-063). SW 사전과 같은 수명.
  const [protocols, setProtocols] = useState<Protocol[] | null>(null);
  // 선언 사전 둘 — 구성 탭이 id 를 이름으로 읽고, 초안이면 고르기 후보가 된다
  // (TASK-162 ⓑ). 규약 사전과 같은 수명·같은 자가회복.
  const [workInstructions, setWorkInstructions] = useState<WorkInstructionPack[] | null>(null);
  const [jobTemplates, setJobTemplates] = useState<JobTemplate[] | null>(null);
  // 운반물 선언 사전 (TASK-165 S3) — 같은 수명 · 같은 자가회복.
  const [payloads, setPayloads] = useState<Payload[] | null>(null);
  const [models, setModels] = useState<RobotModel[] | null>(null);
  useEffect(() => {
    // 구성 탭과 승격 게이트 탭(대상 요약의 소프트웨어 이름)이 쓴다.
    if ((tab !== 'composition' && tab !== 'gate') || swPackages !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<SwPackage>>(`/sw-packages${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setSwPackages(paged.items);
      })
      .catch(() => {
        /* SW 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, swPackages]);
  useEffect(() => {
    if (tab !== 'composition' || protocols !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<Protocol>>(`/protocols${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setProtocols(paged.items);
      })
      .catch(() => {
        /* 규약 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, protocols]);
  useEffect(() => {
    if (tab !== 'composition' || workInstructions !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<WorkInstructionPack>>(
        `/work-instructions${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`,
      )
      .then((paged) => {
        if (!cancelled) setWorkInstructions(paged.items);
      })
      .catch(() => {
        /* 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, workInstructions]);
  useEffect(() => {
    if (tab !== 'composition' || jobTemplates !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<JobTemplate>>(
        `/job-templates${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`,
      )
      .then((paged) => {
        if (!cancelled) setJobTemplates(paged.items);
      })
      .catch(() => {
        /* 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, jobTemplates]);
  useEffect(() => {
    if (tab !== 'composition' || payloads !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<Payload>>(`/payloads${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setPayloads(paged.items);
      })
      .catch(() => {
        /* 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, payloads]);
  useEffect(() => {
    if (tab !== 'robots' || models !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<RobotModel>>(`/robot-models${buildPageQuery({ page: 0, pageSize: 100, filters: {} })}`)
      .then((paged) => {
        if (!cancelled) setModels(paged.items);
      })
      .catch(() => {
        /* 모델 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, models]);
  // 배정할 로봇 개체 — 로봇 탭 전용, 모델 사전과 같은 수명(ADR-073 · 고르기 콤보 하나).
  const [units, setUnits] = useState<RobotUnit[] | null>(null);
  useEffect(() => {
    if (tab !== 'robots' || units !== null) return;
    let cancelled = false;
    void apiClient
      .get<Paged<RobotUnit>>(
        `/robot-instances${buildPageQuery({ page: 0, pageSize: 200, sort: 'serial_number:asc', filters: {} })}`,
      )
      .then((paged) => {
        if (!cancelled) setUnits(paged.items);
      })
      .catch(() => {
        /* 개체 사전 실패 시 id 로만 표기 — 탭 재진입 때 재시도 */
      });
    return () => {
      cancelled = true;
    };
  }, [tab, units]);

  /**
   * 서버 액션 공통 래퍼 — 성공 여부를 돌려준다.
   * 412 = 낙관 잠금 충돌(coding_convention) → 경고 토스트, 그 외 = 에러 토스트.
   * sync 모드가 성공 후 동기화를 명시한다(#093 Sage — null 컨벤션은 타입으로
   * 강제되지 않아 오용 함정):
   * - 'apply'  = 액션이 돌려준 갱신 엔티티+ETag 를 그대로 반영(재조회 왕복
   *              제거) — 서버가 ETag 를 반환하는 put/postWithMeta 호출에 쓴다
   *              (#101 ⑥부터 전이 응답도 ETag 반환).
   * - 'reload' = 재조회 동기화(기본).
   * - 'none'   = 화면을 떠나는 액션(복사 → 새 상세 이동), 구 화면 재조회 생략.
   * 실패 시에는 모드와 무관하게 재조회한다 — 상태와 ETag 를 재동기화해
   * 재시도가 연쇄 412 로 빠지지 않는다(#092 Sage 리뷰).
   */
  const act = useCallback(
    async (
      action: () => Promise<ApiResponse<Solution> | void>,
      successMessage: string,
      sync: 'apply' | 'reload' | 'none' = 'reload',
    ): Promise<boolean> => {
      setBusy(true);
      try {
        const result = await action();
        if (sync === 'apply' && result && result.etag && idRef.current === id) {
          setSolution(result.data);
          setEtag(result.etag);
        } else if (sync !== 'none') {
          await load();
        }
        toast(successMessage, 'success');
        // 목록 행이 같은 사실(상태 칩 · 배경 버전 · 로봇 수)을 든다 — 옆 칸에 알린다.
        onChanged?.();
        return true;
      } catch (error) {
        if (error instanceof ApiError && error.status === 412) {
          toast(tc('crud.conflictTitle'), 'warning');
        } else {
          toast(error instanceof Error ? error.message : String(error), 'error');
        }
        await load();
        return false;
      } finally {
        setBusy(false);
      }
    },
    [toast, tc, load, id, onChanged],
  );

  /** 정의(전체 치환 PUT) 저장 — ETag/updateBody 는 여기서만 다룬다. */
  const saveDefinition = useCallback(
    (patch: Partial<UpdateSolution>, successMessage: string): Promise<boolean> => {
      const current = solution;
      if (!current) return Promise.resolve(false);
      return act(
        () =>
          apiClient.putWithMeta<Solution>(
            `/solutions/${current.id}`,
            updateBody(current, patch),
            etag ? { ifMatch: etag } : undefined,
          ),
        successMessage,
        'apply',
      );
    },
    [act, solution, etag],
  );

  // 시뮬레이터 후보는 **한 번만** 읽어 두 탭이 나눠 쓴다 — 배정 탭은 이름을 비추기만
  // 하고 고르지 않는다(실행 모드와 함께 구성 탭이 든다).
  const simulators = useSimulatorCandidates();

  /** 로봇 배정 저장 — draft·live 공용 전용 엔드포인트. */
  const saveAssignments = useCallback(
    (rows: AssignmentRow[], successMessage: string): Promise<boolean> => {
      const current = solution;
      if (!current) return Promise.resolve(false);
      return act(
        () =>
          apiClient.putWithMeta<Solution>(
            `/solutions/${current.id}/robot-assignments`,
            { robot_assignments: rows },
            etag ? { ifMatch: etag } : undefined,
          ),
        successMessage,
        'apply',
      );
    },
    [act, solution, etag],
  );

  const dirty = useMemo(
    () => (solution && draft ? JSON.stringify(draft) !== JSON.stringify(draftOf(solution)) : false),
    [solution, draft],
  );

  if (loadError) {
    return (
      <Box sx={{ p: 2 }}>
        <Alert severity="error">{loadError}</Alert>
        <Button startIcon={<ArrowBackIcon />} onClick={() => void navigate('/solutions')} sx={{ mt: 2 }}>
          {t('detail.backToList')}
        </Button>
      </Box>
    );
  }
  if (!solution) {
    return (
      <Box sx={{ p: 4, display: 'flex', justifyContent: 'center' }}>
        <CircularProgress />
      </Box>
    );
  }

  const lifecycle = solution.lifecycle;
  const isDraft = lifecycle === 'draft';
  const isLive = lifecycle === 'live';
  const isRetired = lifecycle === 'retired';
  const running = isRunning(solution.state);
  const chip = lifecycleChip(lifecycle);

  // 전이 응답도 ETag 를 싣게 되어(#101 ⑥ — 서버 json_with_version_etag) 재조회
  // 없이 'apply' 로 직반영한다. If-Match 는 서버 전이 술어에 원자 탑재(#097 B4).
  const startStop = running
    ? () =>
        void act(
          () =>
            apiClient.postWithMeta<Solution>(
              `/solutions/${solution.id}/stop`,
              undefined,
              etag ? { ifMatch: etag } : undefined,
            ),
          t('detail.stopped'),
          'apply',
        )
    : () =>
        void act(
          () =>
            apiClient.postWithMeta<Solution>(
              `/solutions/${solution.id}/start`,
              undefined,
              etag ? { ifMatch: etag } : undefined,
            ),
          t('detail.started'),
          'apply',
        );

  const cloneSolution = () =>
    void act(
      async () => {
        const copy = await apiClient.post<Solution>(`/solutions/${solution.id}/clone`, {
          name: t('detail.cloneName', { name: solution.name }),
        });
        void navigate(`/solutions/${copy.id}`);
      },
      t('detail.cloned'),
      'none',
    );

  // 「편집」 — 초안은 정의 전부를, 라이브는 로봇 배정만 고친다(ADR-020 · 배정은 라이브도 전용 엔드포인트).
  const editing = draft !== null;
  const editLocked = !canWrite
    ? null
    : isDraft
      ? null
      : isLive
        ? tab === 'robots'
          ? null
          : t('detail.reasons.liveEdit')
        : t('detail.reasons.notDraft');
  const startEdit = () => setEdit({ id, draft: draftOf(solution), policyError: null });
  const cancelEdit = () => setEdit(null);
  const saveEdit = async () => {
    if (!draft) return;
    if (!isDraft) {
      if (await saveAssignments(draft.robot_assignments, t('detail.saved'))) setEdit(null);
      return;
    }
    let policy: unknown;
    try {
      policy = JSON.parse(draft.policy) as unknown;
    } catch {
      // 틀린 정책은 그 탭에서 말한다 — 다른 탭에서 저장을 눌렀어도.
      setEdit({ id, draft, policyError: t('detail.policies.invalidJson') });
      setTab('policies');
      return;
    }
    const ok = await saveDefinition(
      {
        sim_order_sw_instance_id: draft.sim_order_sw_instance_id || null,
        sim_robot_sw_instance_id: draft.sim_robot_sw_instance_id || null,
        sw_package_ids: draft.sw_package_ids,
        work_instruction_ids: draft.work_instruction_ids,
        job_template_ids: draft.job_template_ids,
        payload_ids: draft.payload_ids,
        robot_assignments: draft.robot_assignments,
        policy_json: policy,
      },
      t('detail.saved'),
    );
    if (ok) setEdit(null);
  };
  // 편집 중에는 화면을 떠나거나 정의를 따로 쓰는 버튼을 잠근다 — 초안이 조용히 사라지지 않게.
  const editingReason = editing ? t('detail.reasons.editing') : null;
  const stateKey = stateLabelKey(solution.state);

  return (
    <Stack sx={{ flex: 1, minHeight: 0 }}>
      {/* ── 머리 ── 첫 줄 = 이름 + 칩 + 「편집」, 둘째 줄 = 액션(늘 한 줄 · 탭 줄이 오르내리지 않는다), 셋째 줄 = 속성. */}
      <Box sx={{ px: 2.5, pt: 2.25, pb: 2, flex: 'none' }}>
        {/* 첫 줄 높이는 「편집」 버튼 몫으로 고정 — 편집 중 버튼이 숨어도 아래 줄이 오르내리지 않는다. */}
        <Stack direction="row" spacing={2} alignItems="center" sx={{ minHeight: 36 }}>
          <Stack direction="row" alignItems="center" useFlexGap sx={{ flex: 1, minWidth: 0, flexWrap: 'wrap', columnGap: 1.25, rowGap: 0.5 }}>
            {/* 뒤로 가기는 없다 — 목록이 바로 왼쪽에 있다(TASK-178 S1). */}
            <Typography variant="h5" component="h2" noWrap sx={{ maxWidth: '100%' }}>
              {solution.name}
            </Typography>
            <Chip
              label={t(`solutions.lifecycle.${lifecycle}`, { defaultValue: lifecycle })}
              color={chip.color}
              variant={chip.variant}
              data-testid="solution-lifecycle-chip"
            />
            {isLive && (
              <Chip
                color={running ? 'success' : 'default'}
                variant="outlined"
                label={stateKey ? t(stateKey) : solution.state}
                data-testid="solution-state-chip"
              />
            )}
            {editing && (
              <Chip
                color="warning"
                variant="outlined"
                label={tc('detail.editing')}
                data-testid="detail-editing"
                sx={{ height: 22, fontSize: fs.tag, fontWeight: 700 }}
              />
            )}
          </Stack>
          {canWrite && !editing && (
            <HeaderAction reason={editLocked}>
              <Button
                variant="outlined"
                color="inherit"
                startIcon={<EditIcon />}
                disabled={busy || editLocked !== null}
                onClick={startEdit}
                data-testid="detail-edit"
              >
                {tc('action.edit')}
              </Button>
            </HeaderAction>
          )}
        </Stack>
        {/*
         * #195 D8 — 권한이 없으면 숨기고, 상태 때문에 못 쓰면 **보이되 잠그고 사유를 툴팁**으로 말한다.
         * 승격 버튼은 머리에 없다 (Master #198) — 게이트 탭이 체크리스트와 실행을 한자리에 든다.
         */}
        <Stack direction="row" spacing={1} sx={{ mt: 1.5, flexWrap: 'nowrap', overflowX: 'auto' }}>
          {canOperate && (
            <HeaderAction reason={isRetired ? t('detail.reasons.retired') : editingReason}>
              {/* 시작 = 채움 · 정지 = 회색 외곽선(주문 시뮬과 같다 · D4). */}
              <Button
                variant={running ? 'outlined' : 'contained'}
                color={running ? 'inherit' : 'primary'}
                startIcon={running ? <StopIcon /> : <PlayArrowIcon />}
                disabled={busy || isRetired || editing}
                onClick={startStop}
                sx={{ flex: 'none' }}
              >
                {running ? t('detail.stop') : t('detail.start')}
              </Button>
            </HeaderAction>
          )}
          {canWrite && (
            <HeaderAction reason={isDraft ? editingReason : t('detail.reasons.notDraft')}>
              <Button
                variant="outlined"
                color="inherit"
                disabled={busy || !isDraft || editing}
                onClick={() => void navigate(`/solutions/${solution.id}/layout`)}
                sx={{ flex: 'none' }}
              >
                {t('detail.editLayout')}
              </Button>
            </HeaderAction>
          )}
          {canWrite && (
            <HeaderAction reason={isDraft ? editingReason : t('detail.reasons.notDraft')}>
              <Button
                variant="outlined"
                color="inherit"
                disabled={busy || !isDraft || editing}
                onClick={() => setRepinOpen(true)}
                sx={{ flex: 'none' }}
              >
                {t('detail.updateBackground')}
              </Button>
            </HeaderAction>
          )}
          {canWrite && (
            <HeaderAction reason={editingReason}>
              <Button variant="outlined" color="inherit" disabled={busy || editing} onClick={cloneSolution} sx={{ flex: 'none' }}>
                {t('detail.clone')}
              </Button>
            </HeaderAction>
          )}
          {/* 참조표는 라이프사이클과 무관하게 낸다(#195 D9) — 초안은 시트 머리가 「승격 전」을 말한다. */}
          <HeaderAction reason={isDraft ? t('detail.referenceSheetHint') : null} asHint>
            <Button
              variant="outlined"
              color="inherit"
              disabled={sheetBusy}
              data-testid="solution-reference-sheet"
              onClick={(e) => setSheetAnchor(e.currentTarget)}
              sx={{ flex: 'none' }}
            >
              {t('detail.referenceSheet')}
            </Button>
          </HeaderAction>
          <Menu anchorEl={sheetAnchor} open={sheetAnchor !== null} onClose={() => setSheetAnchor(null)}>
            {SHEET_FORMATS.map((format) => (
              <MenuItem key={format} onClick={() => void exportSheet(format)}>
                {t(`detail.referenceSheetFormats.${format}`)}
              </MenuItem>
            ))}
          </Menu>
        </Stack>
        {/* 속성 한 줄(시안) — 권한 안내는 늘 떠 있지 않고 페이지 안내(「?」)가 든다(규칙 3 · 4).
            배경 핀은 구성 탭 첫 행이 든다(마스터 1차 수정). 「최근 게이트」 칸은 게이트 결과를 싣는 계약이 없어 두지 않는다. */}
        <Stack direction="row" spacing={3} flexWrap="wrap" useFlexGap sx={{ mt: 1.75 }} data-testid="solution-attributes">
          {[
            { key: 'organization', label: t('detail.attrs.organization'), value: orgLabel(solution.organization_id ?? null) },
            {
              // 실행 모드 = 이 솔루션이 무엇을 켜는가(ADR-070). 시뮬레이터 둘은 구성 탭이 든다.
              key: 'runMode',
              label: t('detail.attrs.runMode'),
              value: t(`solutions.runMode.${runModeOf(solution.environment_profile)}`),
              testId: 'solution-run-mode-attr',
            },
            { key: 'robots', label: t('detail.attrs.robots'), value: t('detail.attrs.robotsValue', { count: robotCountOf(solution.robot_assignments) }) },
            { key: 'updatedAt', label: t('detail.attrs.updatedAt'), value: formatDateTime(solution.updated_at) },
          ].map((attr) => (
            <Box key={attr.key}>
              <Typography variant="caption" color="text.secondary" component="div">
                {attr.label}
              </Typography>
              <Typography variant="body2" fontWeight={600} data-testid={attr.testId}>
                {attr.value}
              </Typography>
            </Box>
          ))}
        </Stack>
      </Box>

      {/* ── 탭 ── 머리 · 탭은 서 있고, 본문만 스크롤한다(저장 막대는 밖 · 게이트 실행 줄은 바닥에 붙는다). */}
      <Tabs value={tab} onChange={(_, value: TabKey) => setTab(value)} sx={{ borderBottom: 1, borderColor: 'divider', px: 1.25, flex: 'none' }}>
        <Tab value="composition" label={t('detail.tabs.composition')} />
        <Tab value="robots" label={t('detail.tabs.robots')} />
        <Tab value="policies" label={t('detail.tabs.policies')} />
        <Tab value="history" label={t('detail.tabs.history')} />
        <Tab value="gate" label={t('detail.tabs.gate')} />
      </Tabs>
      <Box
        className={editing ? 'probe-form' : undefined}
        sx={{ flex: 1, minHeight: 0, overflowY: 'auto', px: 2.5, pt: 2, pb: tab === 'gate' ? 0 : 2.5 }}
      >
        {tab === 'composition' && (
          <CompositionTab
            solution={solution}
            draft={isDraft ? draft : null}
            patchDraft={patchDraft}
            map={map}
            swPackages={swPackages ?? []}
            protocols={protocols ?? []}
            workInstructions={workInstructions ?? []}
            jobTemplates={jobTemplates ?? []}
            payloads={payloads ?? []}
            busy={busy}
            simulators={simulators}
            onOpenLineage={() => setLineageOpen(true)}
          />
        )}
        {tab === 'robots' && (
          <RobotsTab
            solution={solution}
            models={models ?? []}
            units={units ?? []}
            rows={draft ? draft.robot_assignments : parseAssignments(solution.robot_assignments)}
            onRowsChange={draft ? (rows) => patchDraft({ robot_assignments: rows }) : null}
            busy={busy}
            simulators={simulators}
          />
        )}
        {tab === 'policies' && (
          <PoliciesTab
            solution={solution}
            policy={isDraft && draft ? draft.policy : null}
            error={policyError}
            onPolicyChange={(policy) => patchDraft({ policy })}
          />
        )}
        {/* 게이트는 권한이 없어도 **읽을 수 있다** — 「올라갈 수 있는 상태인가」는
            Manager 도 알아야 하는 사실이고, 막는 것은 실행 버튼이다(규칙 18). */}
        {tab === 'gate' && (
          <PromotionGatePanel
            solution={solution}
            backgroundName={map?.name ?? null}
            swPackages={swPackages}
            canPromote={canPromote}
            blockedReason={
              editing
                ? t('detail.reasons.editing')
                : running
                  ? t('detail.reasons.running')
                  : !isDraft && !isRetired
                    ? t('detail.reasons.notDraft')
                    : null
            }
            onPromoted={() => {
              void load();
              onChanged?.();
            }}
          />
        )}
        {tab === 'history' && <HistoryTab solutionId={solution.id} version={solution.version} />}
      </Box>
      {editing && (
        <EditToggleBar
          onCancel={cancelEdit}
          onSave={() => void saveEdit()}
          saving={busy}
          saveDisabled={!dirty}
          note={isLive ? t('detail.liveEditNote') : undefined}
        />
      )}

      {/* 다이얼로그 상태 리셋 = 열릴 때만 마운트(리마운트 관용구, lint set-state-in-effect 회피) */}
      {lineageOpen && (
        <VersionLineagePanel
          map={map}
          pinnedHash={solution.world_pack_hash ?? null}
          open
          onClose={() => setLineageOpen(false)}
        />
      )}
      {repinOpen && (
        <RepinDialog
          solution={solution}
          mapName={map?.name ?? null}
          open
          onClose={() => setRepinOpen(false)}
          saveDefinition={saveDefinition}
        />
      )}
    </Stack>
  );
}

type SaveDefinitionFn = (
  patch: Partial<UpdateSolution>,
  successMessage: string,
) => Promise<boolean>;

/** 정의 전체 갱신 바디 — 서버 UpdateSolution은 전체 치환 계약이라 현재 값을 승계한다. */
function updateBody(solution: Solution, patch: Partial<UpdateSolution>): UpdateSolution {
  return {
    name: solution.name,
    robot_assignments: solution.robot_assignments,
    policy_json: solution.policy_json,
    sw_package_ids: solution.sw_package_ids,
    // 서버가 그대로 덮는 열들이라 **보내지 않으면 지워진다**(`map_version_id` 만
    // `COALESCE` 로 지켜진다). 시뮬레이터 둘이 합류하면서 이것이 값을 잃는 자리가
    // 됐다 — 조직 라벨은 그전부터 그랬다.
    organization_id: solution.organization_id,
    sim_order_sw_instance_id: solution.sim_order_sw_instance_id,
    sim_robot_sw_instance_id: solution.sim_robot_sw_instance_id,
    work_instruction_ids: solution.work_instruction_ids,
    job_template_ids: solution.job_template_ids,
    payload_ids: solution.payload_ids,
    ...patch,
  };
}

// ── 구성 탭 — Run Bundle 핀 매니페스트 (J5) ─────────────────────────────

/** `solutions.protocol_pins` — 서버가 승격 때 쓰는 `[{ protocol_id, version }]`; 모양이 어긋난 항목은 버린다. */
function parseProtocolPins(value: unknown): Array<{ protocol_id: string; version: number }> {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (!item || typeof item !== 'object') return [];
    const pin = item as Record<string, unknown>;
    return typeof pin.protocol_id === 'string' && typeof pin.version === 'number'
      ? [{ protocol_id: pin.protocol_id, version: pin.version }]
      : [];
  });
}

/** `{ <idKey>, version }` 핀 배열 — 모양이 어긋난 항목은 버린다(규약 핀과 같은 규칙). */
function parseMasterPins(value: unknown, idKey: string): Array<{ id: string; version: number }> {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (!item || typeof item !== 'object') return [];
    const pin = item as Record<string, unknown>;
    const id = pin[idKey];
    return typeof id === 'string' && typeof pin.version === 'number' ? [{ id, version: pin.version }] : [];
  });
}

/**
 * 기준정보 선언 한 줄 — 작업지시서와 작업양식이 같은 모양이다 (TASK-162 ⓑ).
 *
 * 초안은 **선언**을 고치고, 라이브 · 은퇴는 승격이 얼린 **핀**을 `이름@v{n}` 으로
 * 읽는다. 규약 핀 줄과 같은 규칙이되 거는 자리가 다르다: 규약은 오버레이가 참조를
 * 들어 여기서 고칠 것이 없고, 이 둘은 솔루션이 직접 든다.
 */
function MasterDeclarationRow({
  lifecycle,
  declaredIds,
  pins,
  options,
  editable,
  busy,
  onChange,
  testId,
}: {
  lifecycle: string;
  declaredIds: string[];
  /** 승격이 얼린 핀. 버전이 없는 기준정보(운반물)는 `null` — 라이브도 선언을 그대로 읽는다. */
  pins: Array<{ id: string; version: number }> | null;
  options: Array<{ id: string; name: string }>;
  editable: boolean;
  busy: boolean;
  onChange: (next: string[]) => void;
  testId: string;
}) {
  const { t } = useTranslation('solution');
  const nameOf = (id: string) => options.find((o) => o.id === id)?.name ?? shortHash(id);

  if (lifecycle !== 'draft' && pins === null) {
    return (
      <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-testid={`${testId}-pinned`}>
        {declaredIds.length === 0 && (
          <Typography variant="body2" color="probe.textFaint">
            {t('detail.manifest.noDeclaration')}
          </Typography>
        )}
        {declaredIds.map((id) => (
          <Chip key={id} variant="outlined" label={nameOf(id)} />
        ))}
      </Stack>
    );
  }

  if (lifecycle !== 'draft' && pins !== null) {
    return (
      <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-testid={`${testId}-pinned`}>
        {pins.length === 0 && (
          <Typography variant="body2" color="probe.textFaint">
            {t('detail.manifest.noMasterPins')}
          </Typography>
        )}
        {pins.map((pin) => (
          <Chip key={`${pin.id}@${pin.version}`} variant="outlined" label={`${nameOf(pin.id)}@v${pin.version}`} />
        ))}
      </Stack>
    );
  }

  if (!editable) {
    return (
      <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-testid={`${testId}-declared`}>
        {declaredIds.length === 0 && (
          <Typography variant="body2" color="probe.textFaint">
            {t('detail.manifest.noDeclaration')}
          </Typography>
        )}
        {declaredIds.map((id) => (
          <Chip
            key={id}
            variant="outlined"
            sx={{ borderStyle: 'dashed', color: 'text.secondary' }}
            label={
              <>
                <Box component="span" sx={{ fontSize: fs.tag, fontWeight: 700, mr: 0.5 }}>
                  {t('detail.manifest.protocolPinsPlanned')}
                </Box>
                {nameOf(id)}
              </>
            }
          />
        ))}
      </Stack>
    );
  }

  return (
    <Stack spacing={0.5} sx={{ minWidth: 320 }} data-testid={`${testId}-editor`}>
      <Autocomplete
        multiple
        options={options}
        getOptionLabel={(o) => o.name}
        isOptionEqualToValue={(a, b) => a.id === b.id}
        value={options.filter((o) => declaredIds.includes(o.id))}
        disabled={busy}
        onChange={(_, value) => {
          // 사전 100건 밖의 선언은 저장 시 보존한다 — SW 핀과 같은 규칙.
          const known = new Set(options.map((o) => o.id));
          const preserved = declaredIds.filter((id) => !known.has(id));
          onChange([...new Set([...value.map((o) => o.id), ...preserved])]);
        }}
        renderInput={(params) => <TextField {...params} placeholder={t('detail.manifest.declarePlaceholder')} />}
      />
      {declaredIds.length > 0 && pins !== null && (
        <Typography variant="caption" color="text.secondary" fontWeight={600}>
          {t('detail.manifest.declareNote')}
        </Typography>
      )}
    </Stack>
  );
}

/** `solutions.sw_release_pins` — 승격이 쓴 `[{ package_id, release_id, version }]`. */
function parseSwReleasePins(value: unknown): Array<{ package_id: string; version: string }> {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (!item || typeof item !== 'object') return [];
    const pin = item as Record<string, unknown>;
    return typeof pin.package_id === 'string' && typeof pin.version === 'string'
      ? [{ package_id: pin.package_id, version: pin.version }]
      : [];
  });
}

function CompositionTab({
  solution,
  draft,
  patchDraft,
  map,
  swPackages,
  protocols,
  workInstructions,
  jobTemplates,
  payloads,
  busy,
  simulators,
  onOpenLineage,
}: {
  solution: Solution;
  /** 편집 중(초안)이면 고치는 값 — `null` 이면 읽기다. */
  draft: EditDraft | null;
  patchDraft: (patch: Partial<EditDraft>) => void;
  map: BackgroundMap | null;
  swPackages: SwPackage[];
  protocols: Protocol[];
  workInstructions: WorkInstructionPack[];
  jobTemplates: JobTemplate[];
  payloads: Payload[];
  busy: boolean;
  simulators: { items: SwInstanceRow[]; loading: boolean };
  onOpenLineage: () => void;
}) {
  const { t } = useTranslation('solution');
  const editable = draft !== null;
  const pinnedVersion = useMapVersion(solution.map_id, solution.map_version_id);

  // 오버레이는 ADR-020 합성 5요소 중 **솔루션이 유일하게 소유하고 편집하는**
  // 부분인데 매니페스트에서 빠져 있었다(#111 시안 대조). 배경·정책·SW 핀만
  // 보이면 "이 번들이 고정한 구성"을 읽고도 레이아웃을 그렸는지조차 알 수 없다.
  const overlay = useOverlayDocument(solution.id);
  // 다섯 객체 수 전부(#195 11.5) — 비었는지 판정도 같은 다섯으로.
  const overlayCounts = overlay.loading
    ? null
    : {
        nodes: overlay.doc.nodes.length,
        links: overlay.doc.links.length,
        zones: overlay.doc.zones.length,
        equipments: overlay.doc.equipments.length,
        ports: overlay.doc.ports.length,
      };
  const overlayEmpty =
    overlayCounts !== null && Object.values(overlayCounts).every((n) => n === 0);

  const pinnedIds = draft ? draft.sw_package_ids : asStringArray(solution.sw_package_ids);
  // 규약 핀 (ADR-063 결정 6): 초안은 승격 때 오버레이 참조를 핀하므로 참조 수만 보이고,
  // 라이브·은퇴는 `{protocol_id, version}` 그대로 — 핀이 곧 스냅샷이다.
  const protocolPins = parseProtocolPins(solution.protocol_pins);
  const overlayProtocolRefs = [
    ...new Set(overlay.doc.ports.flatMap((p) => (p.direct_comm ? [p.direct_comm.protocol_id] : []))),
  ];
  const protocolName = (id: string) => protocols.find((p) => p.id === id)?.name ?? shortHash(id);
  const pinned = pinnedIds.map(
    (pid) => swPackages.find((p) => p.id === pid) ?? null,
  );
  // SW 핀 (B47 · 0074): 초안이 **계열**을 선언하고 승격이 그 계열의 **최신 판**을
  // 얼린다. 그래서 초안은 고르는 칸을, 라이브 · 은퇴는 `이름@버전` 을 읽는다 —
  // ADR-020 §87 의 매니페스트가 「SW 패키지 **버전들**」을 요구하는 자리다.
  const swReleasePins = parseSwReleasePins(solution.sw_release_pins);
  const policyCount = useMemo(() => {
    const value = solution.policy_json;
    if (Array.isArray(value)) return value.length;
    if (value && typeof value === 'object') return Object.keys(value).length;
    return 0;
  }, [solution.policy_json]);

  const runMode = runModeOf(solution.environment_profile);
  const simNames = [
    simulatorName(solution.sim_order_sw_instance_id, simulators.items),
    simulatorName(solution.sim_robot_sw_instance_id, simulators.items),
  ];

  const rows: Array<{ label: string; content: React.ReactNode }> = [
    {
      label: t('detail.manifest.runMode'),
      content: (
        <Stack spacing={0.75} sx={{ minWidth: 320 }} data-testid="solution-run-mode-row">
          {/* 모드 자체는 **읽기**다 — 라이브로 올리는 것은 승격 게이트 하나이고(ADR-022 ·
              `promote` 가 라이프사이클과 프로파일을 함께 세운다), 초안의 프로파일만 라이브로
              돌리면 시작도 승격도 못 하는 막다른 상태가 된다. 축은 감추지 않고(규칙 18)
              바꾸는 길이 어디인지 옆에서 말한다. */}
          <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap>
            <RunModeSegment value={runMode} />
            <Typography variant="caption" color="probe.textFaint">
              {t('detail.manifest.runModeByPromotion')}
            </Typography>
          </Stack>
          {runMode === 'SIMULATION' &&
            (draft ? (
              <Stack direction="row" spacing={1} flexWrap="wrap" useFlexGap>
                <SimulatorSelect
                  which="order"
                  value={draft.sim_order_sw_instance_id}
                  items={simulators.items}
                  loading={simulators.loading}
                  disabled={busy}
                  onChange={(next) => patchDraft({ sim_order_sw_instance_id: next })}
                />
                <SimulatorSelect
                  which="robot"
                  value={draft.sim_robot_sw_instance_id}
                  items={simulators.items}
                  loading={simulators.loading}
                  disabled={busy}
                  onChange={(next) => patchDraft({ sim_robot_sw_instance_id: next })}
                />
              </Stack>
            ) : (
              <Typography variant="body2" color={simNames.some(Boolean) ? undefined : 'probe.textFaint'}>
                {simNames.some(Boolean)
                  ? simNames.map((n) => n ?? '—').join(' · ')
                  : t('detail.manifest.runModeSimulators')}
              </Typography>
            ))}
        </Stack>
      ),
    },
    {
      label: t('detail.manifest.background'),
      content: (
        <Stack direction="row" spacing={1} alignItems="center">
          <Typography variant="body2" data-testid="solution-background-pin">
            {map?.name ?? ''}{' '}
            {pinnedVersion && <Box component="span" data-testid="solution-pinned-version">v{pinnedVersion.version_no} </Box>}
            {/* 해시 = 승격 산출물(ADR-067): 라이브·보관만 갖고, 초안은 승격 때 생긴다 */}
            {solution.world_pack_hash ? (
              <Box component="span" sx={{ fontFamily: MONO_FONT, color: 'text.secondary' }}>
                @{shortHash(solution.world_pack_hash)}
              </Box>
            ) : (
              <Box component="span" sx={{ color: 'text.secondary' }} data-testid="solution-pack-pending">
                · {t('detail.manifest.packPending')}
              </Box>
            )}
          </Typography>
          <Link component="button" type="button" variant="body2" onClick={onOpenLineage}>
            {t('detail.manifest.viewLineage')}
          </Link>
        </Stack>
      ),
    },
    {
      label: t('detail.manifest.overlay'),
      content: overlayCounts === null ? (
        <Typography variant="body2" color="text.secondary">
          {t('detail.manifest.overlayLoading')}
        </Typography>
      ) : (
        <Typography variant="body2" color={overlayEmpty ? 'probe.textFaint' : undefined}>
          {overlayEmpty
            ? t('detail.manifest.overlayEmpty')
            : t('detail.manifest.overlayCounts', overlayCounts)}
        </Typography>
      ),
    },
    {
      label: t('detail.manifest.policies'),
      content: (
        <Typography variant="body2">
          {policyCount > 0
            ? t('detail.manifest.policyCount', { count: policyCount })
            : t('detail.manifest.noPolicies')}
        </Typography>
      ),
    },
    {
      label: t('detail.manifest.swPins'),
      content: editable ? (
        <Stack spacing={0.5} sx={{ minWidth: 320 }}>
          <Autocomplete
            multiple
            options={swPackages}
            getOptionLabel={(p) => p.name}
            isOptionEqualToValue={(a, b) => a.id === b.id}
            value={swPackages.filter((p) => pinnedIds.includes(p.id))}
            disabled={busy}
            onChange={(_, value) => {
              // Autocomplete 가 못 보는 핀(사전 100건 밖·사전 로드 실패)은
              // 저장 시 원본을 보존한다 — 058D capabilityList 와 동일 규칙.
              const known = new Set(swPackages.map((p) => p.id));
              const preserved = pinnedIds.filter((pid) => !known.has(pid));
              patchDraft({ sw_package_ids: [...new Set([...value.map((p) => p.id), ...preserved])] });
            }}
            renderInput={(params) => (
              <TextField {...params} placeholder={t('detail.manifest.swPlaceholder')} />
            )}
          />
          {pinnedIds.some((pid) => !swPackages.some((p) => p.id === pid)) &&
            swPackages.length > 0 && (
              <Typography variant="caption" color="probe.textFaint">
                {t('detail.manifest.swPreserved', {
                  count: pinnedIds.filter((pid) => !swPackages.some((p) => p.id === pid)).length,
                })}
              </Typography>
            )}
          {pinnedIds.length > 0 && (
            <Typography variant="caption" color="text.secondary" fontWeight={600}>
              {t('detail.manifest.swDraftNote')}
            </Typography>
          )}
        </Stack>
      ) : solution.lifecycle !== 'draft' ? (
        <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-testid="solution-sw-pinned">
          {swReleasePins.length === 0 && (
            <Typography variant="body2" color="probe.textFaint">
              {t('detail.manifest.noSwPins')}
            </Typography>
          )}
          {swReleasePins.map((pin) => (
            <Chip
              key={`${pin.package_id}@${pin.version}`}
              variant="outlined"
              label={`${swPackages.find((p) => p.id === pin.package_id)?.name ?? shortHash(pin.package_id)}@${pin.version}`}
            />
          ))}
        </Stack>
      ) : (
        <Stack direction="row" spacing={0.5} flexWrap="wrap" useFlexGap>
          {pinned.length === 0 && (
            <Typography variant="body2" color="probe.textFaint">
              {t('detail.manifest.noSwPins')}
            </Typography>
          )}
          {pinned.map((p, index) => (
            <Chip
              key={pinnedIds[index]}
              label={p ? p.name : shortHash(pinnedIds[index])}
            />
          ))}
        </Stack>
      ),
    },
    {
      label: t('detail.manifest.protocolPins'),
      // 시안 B: 초안의 칩은 라이브와 같은 자리·크기로 서되 **점선 테두리 + 「예정」** 을
      // 달고 행 끝에 「승격 시 head 버전으로 핀합니다」 — 미리보기이지 핀이 아니다.
      // 색으로 가르지 않는다(WCAG). 라이브·은퇴는 실선 `이름@v{n}`.
      content:
        solution.lifecycle === 'draft' ? (
          <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-protocol-pins="draft">
            {overlayProtocolRefs.length === 0 && (
              <Typography variant="body2" color="probe.textFaint">
                {t('detail.manifest.protocolPinsDraftNone')}
              </Typography>
            )}
            {overlayProtocolRefs.map((id) => (
              <Chip
                key={id}
                variant="outlined"
                sx={{ borderStyle: 'dashed', color: 'text.secondary' }}
                label={
                  <>
                    <Box component="span" sx={{ fontSize: fs.tag, fontWeight: 700, mr: 0.5 }}>
                      {t('detail.manifest.protocolPinsPlanned')}
                    </Box>
                    {protocolName(id)}
                  </>
                }
              />
            ))}
            {overlayProtocolRefs.length > 0 && (
              <Typography variant="caption" color="text.secondary" fontWeight={600}>
                {t('detail.manifest.protocolPinsDraftNote')}
              </Typography>
            )}
          </Stack>
        ) : (
          <Stack direction="row" spacing={0.75} alignItems="center" flexWrap="wrap" useFlexGap data-protocol-pins="pinned">
            {protocolPins.length === 0 && (
              <Typography variant="body2" color="probe.textFaint">
                {t('detail.manifest.noProtocolPins')}
              </Typography>
            )}
            {protocolPins.map((pin) => (
              <Chip key={`${pin.protocol_id}@${pin.version}`} variant="outlined" label={`${protocolName(pin.protocol_id)}@v${pin.version}`} />
            ))}
          </Stack>
        ),
    },
    {
      label: t('detail.manifest.workInstructions'),
      content: (
        <MasterDeclarationRow
          lifecycle={solution.lifecycle}
          declaredIds={draft ? draft.work_instruction_ids : asStringArray(solution.work_instruction_ids)}
          pins={parseMasterPins(solution.work_instruction_pins, 'pack_id')}
          options={narrowByOrganization(
            workInstructions,
            solution.organization_id,
            asStringArray(solution.work_instruction_ids),
          )}
          editable={editable}
          busy={busy}
          onChange={(next) => patchDraft({ work_instruction_ids: next })}
          testId="solution-work-instructions"
        />
      ),
    },
    {
      label: t('detail.manifest.jobTemplates'),
      content: (
        <MasterDeclarationRow
          lifecycle={solution.lifecycle}
          declaredIds={draft ? draft.job_template_ids : asStringArray(solution.job_template_ids)}
          pins={parseMasterPins(solution.job_template_pins, 'template_id')}
          options={narrowByOrganization(
            jobTemplates,
            solution.organization_id,
            asStringArray(solution.job_template_ids),
          )}
          editable={editable}
          busy={busy}
          onChange={(next) => patchDraft({ job_template_ids: next })}
          testId="solution-job-templates"
        />
      ),
    },
    {
      // 운반물은 버전이 없어 핀이 없다 — 라이브도 선언을 그대로 읽는다 (TASK-165 S3).
      // 게이트가 이 선언으로 「나를 수 있는 로봇이 있는가」와 적재 시 폭을 판정한다.
      label: t('detail.manifest.payloads'),
      content: (
        <MasterDeclarationRow
          lifecycle={solution.lifecycle}
          declaredIds={draft ? draft.payload_ids : asStringArray(solution.payload_ids)}
          pins={null}
          options={payloads}
          editable={editable}
          busy={busy}
          onChange={(next) => patchDraft({ payload_ids: next })}
          testId="solution-payloads"
        />
      ),
    },
  ];

  // 제목 + 표 머리 띠(시안). 상세 칸이 이미 카드라 테두리를 한 겹 더 두르지 않는다(규칙 8).
  return (
    <Stack>
      <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1 }}>
        <Typography variant="subtitle2">{t('detail.manifest.title')}</Typography>
        <Chip label={t('detail.manifest.count', { count: rows.length })} color="primary" variant="outlined" sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }} />
      </Stack>
      <Stack
        direction="row"
        spacing={1.5}
        sx={{ px: 1, py: 0.75, bgcolor: 'probe.bgSubtle', borderBottom: 1, borderColor: 'divider' }}
      >
        <Typography variant="caption" color="text.secondary" sx={{ width: 110, flexShrink: 0 }}>
          {t('detail.manifest.colItem')}
        </Typography>
        <Typography variant="caption" color="text.secondary">
          {t('detail.manifest.colValue')}
        </Typography>
      </Stack>
      {rows.map((row) => (
        <Stack key={row.label} direction="row" spacing={1.5} alignItems="center" sx={{ px: 1, py: 1, borderBottom: 1, borderColor: 'divider' }}>
          <Typography variant="body2" sx={{ width: 110, fontWeight: 600, color: 'text.secondary', flexShrink: 0 }}>
            {row.label}
          </Typography>
          <Box sx={{ flex: 1, minWidth: 0 }}>{row.content}</Box>
        </Stack>
      ))}
    </Stack>
  );
}

// ── 로봇 배정 탭 (J5) ────────────────────────────────────────────────

/** 탭 안의 절 제목 — 구성 탭과 같은 꼴(테두리 없는 제목 + 건수 칩 · 규칙 8). */
function SectionTitle({ title, count }: { title: string; count?: string }) {
  return (
    <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1 }}>
      <Typography variant="subtitle2">{title}</Typography>
      {count !== undefined && (
        <Chip label={count} color="primary" variant="outlined" sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }} />
      )}
    </Stack>
  );
}

/**
 * 로봇 배정은 한 모양이다(ADR-073) — 초안이든 라이브든, 시뮬레이션이든 실물이든 **로봇
 * 개체를 고르고**, 대수는 고른 수에서 나온다. 고르기는 콤보 하나에 전체 목록(규칙 23):
 * 모델로 묶어 보이고, 행은 모델마다 저절로 선다. 빼는 조작은 칩 하나다(행이 비면 행도 사라진다).
 * 고치는 것은 「편집」 중에만이고(`onRowsChange`), 저장은 머리 토글의 저장 막대가 한다.
 */
function RobotsTab({
  solution,
  models,
  units,
  rows,
  onRowsChange,
  busy,
  simulators,
}: {
  solution: Solution;
  models: RobotModel[];
  units: RobotUnit[];
  rows: AssignmentRow[];
  /** 편집 중이면 배정을 고친다 — `null` 이면 읽기다. */
  onRowsChange: ((rows: AssignmentRow[]) => void) | null;
  busy: boolean;
  simulators: { items: SwInstanceRow[]; loading: boolean };
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const [picked, setPicked] = useState<RobotUnit[]>([]);
  const editable = onRowsChange !== null;

  const modelName = (mid: string) => models.find((m) => m.id === mid)?.name ?? shortHash(mid);
  const unitName = (id: string) => units.find((u) => u.id === id)?.serial_number ?? shortHash(id);
  const assigned = new Set(rows.flatMap((row) => row.instances));
  const candidates = units
    .filter((u) => !assigned.has(u.id))
    .sort((a, b) => modelName(a.model_id).localeCompare(modelName(b.model_id)));

  const addPicked = () => {
    if (!onRowsChange || picked.length === 0) return;
    const next = rows.map((row) => ({ ...row, instances: [...row.instances] }));
    for (const unit of picked) {
      const row = next.find((r) => r.model_id === unit.model_id);
      if (row) row.instances.push(unit.id);
      else next.push({ model_id: unit.model_id, instances: [unit.id] });
    }
    onRowsChange(next);
    setPicked([]);
  };

  const removeUnit = (unitId: string) =>
    onRowsChange?.(
      rows
        .map((row) => ({ ...row, instances: row.instances.filter((id) => id !== unitId) }))
        .filter((row) => row.instances.length > 0),
    );

  const runMode = runModeOf(solution.environment_profile);
  const simNames = [
    simulatorName(solution.sim_order_sw_instance_id, simulators.items),
    simulatorName(solution.sim_robot_sw_instance_id, simulators.items),
  ].filter(Boolean);

  return (
    <Stack spacing={2.5}>
      {/* 실행 모드와 시뮬레이터는 여기서 **비추기만** 한다 — 배정은 로봇을 정하는 자리이고,
          무엇으로 도는가는 구성이 정한다(ADR-070). 읽기인 이유를 그 자리에서 말한다. */}
      <Stack
        direction="row"
        spacing={1}
        alignItems="center"
        flexWrap="wrap"
        useFlexGap
        data-testid="solution-run-mode-mirror"
      >
        <Chip variant="outlined" label={t(`solutions.runMode.${runMode}`)} />
        {runMode === 'SIMULATION' && (
          <Typography variant="caption" color={simNames.length > 0 ? 'text.secondary' : 'warning.main'}>
            {simNames.length > 0 ? simNames.join(' · ') : t('detail.manifest.runModeSimulators')}
          </Typography>
        )}
        <Box sx={{ flex: 1 }} />
        <Typography variant="caption" color="probe.textFaint">
          {t('detail.robots.runModeNote')}
        </Typography>
      </Stack>
      {solution.lifecycle === 'retired' && (
        <Typography variant="caption" color="probe.textFaint">
          {t('detail.robots.retiredNote')}
        </Typography>
      )}

      {editable && (
        <Box>
          <SectionTitle title={t('detail.robots.addTitle')} />
          <Stack direction="row" spacing={1.5} alignItems="center">
            <Autocomplete
              multiple
              options={candidates}
              groupBy={(u) => modelName(u.model_id)}
              getOptionLabel={(u) => u.serial_number}
              isOptionEqualToValue={(a, b) => a.id === b.id}
              value={picked}
              onChange={(_, value) => setPicked(value)}
              noOptionsText={t('detail.robots.noCandidates')}
              renderInput={(params) => (
                <TextField
                  {...params}
                  placeholder={picked.length === 0 ? t('detail.robots.pickPlaceholder') : undefined}
                  slotProps={{ htmlInput: { ...params.inputProps, 'aria-label': t('detail.robots.pickPlaceholder') } }}
                />
              )}
              sx={{ flex: 1 }}
              data-testid="robot-assign-picker"
            />
            <Button variant="contained" startIcon={<AddIcon />} disabled={busy || picked.length === 0} onClick={addPicked} sx={{ flex: 'none' }}>
              {tc('action.add')}
            </Button>
          </Stack>
        </Box>
      )}

      <Box>
        <SectionTitle title={t('detail.robots.listTitle')} count={t('detail.manifest.count', { count: rows.length })} />
        <Table>
          <TableHead>
            <TableRow>
              <TableCell>{t('detail.robots.model')}</TableCell>
              <TableCell>{t('detail.robots.robots')}</TableCell>
              <TableCell align="right">{t('detail.robots.count')}</TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={3}>
                  <Typography variant="body2" color="probe.textFaint">
                    {t('detail.robots.empty')}
                  </Typography>
                </TableCell>
              </TableRow>
            )}
            {rows.map((row, index) => (
              <TableRow key={`${row.model_id}-${String(index)}`}>
                <TableCell>{modelName(row.model_id)}</TableCell>
                <TableCell>
                  <Stack direction="row" spacing={0.5} flexWrap="wrap" useFlexGap>
                    {row.instances.map((id) => (
                      <Chip
                        key={id}
                        label={unitName(id)}
                        onDelete={editable && !busy ? () => removeUnit(id) : undefined}
                      />
                    ))}
                  </Stack>
                </TableCell>
                <TableCell align="right">
                  {t('detail.robots.countValue', { count: row.instances.length })}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Box>
    </Stack>
  );
}

// ── 정책 탭 (J5) ─────────────────────────────────────────────────────

function PoliciesTab({
  solution,
  policy,
  error,
  onPolicyChange,
}: {
  solution: Solution;
  /** 편집 중(초안)이면 적는 글자 — `null` 이면 읽기다. */
  policy: string | null;
  error: string | null;
  onPolicyChange: (policy: string) => void;
}) {
  const { t } = useTranslation('solution');

  if (policy === null) {
    return (
      <Stack spacing={1.5}>
        {solution.lifecycle !== 'draft' && (
          <Stack direction="row" spacing={1} alignItems="center" sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }}>
            <LockOutlinedIcon sx={{ fontSize: 15, color: 'probe.textFaint' }} />
            <Typography variant="body2" color="text.secondary">
              {solution.lifecycle === 'retired'
                ? t('detail.policies.retiredLock')
                : t('detail.policies.liveLock')}
            </Typography>
          </Stack>
        )}
        <Box component="pre" sx={{ m: 0, p: 1.5, borderRadius: 1, bgcolor: 'action.hover', fontFamily: MONO_FONT, fontSize: fs.body, overflow: 'auto' }}>
          {JSON.stringify(solution.policy_json ?? {}, null, 2)}
        </Box>
      </Stack>
    );
  }

  return (
    <TextField
      fullWidth
      multiline
      minRows={10}
      value={policy}
      onChange={(e) => onPolicyChange(e.target.value)}
      error={!!error}
      helperText={error ?? undefined}
      slotProps={{
        htmlInput: { 'aria-label': t('detail.tabs.policies') },
        input: { sx: { fontFamily: MONO_FONT, fontSize: fs.body } },
      }}
    />
  );
}

// ── 실행 이력 탭 — 감사 타임라인 (J5, 두 축 혼재 #092 확정) ─────────────

function HistoryTab({ solutionId, version }: { solutionId: string; version: number }) {
  const { t } = useTranslation('solution');
  // 실행 축 · 라이프사이클 원문을 화면 낱말로 — 모르는 값은 원문 그대로(F4).
  const label = (value: string) => {
    const key = stateLabelKey(value);
    return key ? t(key) : value;
  };
  const [entries, setEntries] = useState<AuditEntry[]>([]);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<AuditEntry[]>(`/solutions/${solutionId}/history`)
      .then((data) => {
        if (!cancelled) setEntries(data);
      })
      .catch((error: unknown) => {
        if (!cancelled) setLoadError(error instanceof Error ? error.message : String(error));
      });
    return () => {
      cancelled = true;
    };
    // version 은 모든 전이(시작/정지/승격/재핀)마다 증가한다 — 탭을 열어둔 채
    // 수행한 액션의 감사 기록이 곧바로 타임라인에 반영되게 한다(#092 리뷰).
  }, [solutionId, version]);

  if (loadError) return <Alert severity="error">{loadError}</Alert>;

  return (
    <Table>
      <TableHead>
        <TableRow>
          <TableCell sx={{ width: 180 }}>{t('detail.history.time')}</TableCell>
          <TableCell>{t('detail.history.event')}</TableCell>
          <TableCell>{t('detail.history.detail')}</TableCell>
        </TableRow>
      </TableHead>
      <TableBody>
        {entries.length === 0 && (
          <TableRow>
            <TableCell colSpan={3}>
              <Typography variant="body2" color="probe.textFaint">
                {t('detail.history.empty')}
              </Typography>
            </TableCell>
          </TableRow>
        )}
        {entries.map((entry) => {
          const detail = (entry.detail ?? {}) as Record<string, unknown>;
          // 승격 기록은 `to` 없이 `from` 만 싣는다 — 가는 곳은 늘 라이브다.
          const transition =
            typeof detail.from === 'string'
              ? `${label(detail.from)} → ${label(typeof detail.to === 'string' ? detail.to : 'live')}`
              : '';
          return (
            <TableRow key={entry.id}>
              <TableCell sx={{ whiteSpace: 'nowrap' }}>
                {formatDateTime(entry.created_at)}
              </TableCell>
              <TableCell>
                <Chip
                  variant="outlined"
                  label={t(`detail.history.actions.${entry.action}`, { defaultValue: entry.action })}
                />
              </TableCell>
              <TableCell>
                <Typography variant="body2" color="text.secondary">
                  {transition}
                  {detail.forced === true && ` · ${t('detail.history.forced')}`}
                </Typography>
              </TableCell>
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
}

// ── 배경 업데이트(재핀) 다이얼로그 — Draft 전용 (ADR-020) ────────────────

function RepinDialog({
  solution,
  mapName,
  open,
  onClose,
  saveDefinition,
}: {
  solution: Solution;
  mapName: string | null;
  open: boolean;
  onClose: () => void;
  saveDefinition: SaveDefinitionFn;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const { versions } = useMapVersions(open ? solution.map_id : null);
  // 비어 있으면 최신 버전(현재 핀이 아니면)을 고른 것으로 본다 — 여는 까닭이 대개 「최신으로」다.
  const [picked, setPicked] = useState('');
  const latest = versions.find((v) => v.id !== solution.map_version_id);
  const selectedVersion = picked || (latest && versions[0]?.id === latest.id ? latest.id : '');
  const selected = versions.find((v) => v.id === selectedVersion) ?? null;
  const current = versions.find((v) => v.id === solution.map_version_id) ?? null;

  // 성공했을 때만 닫는다 — 실패를 성공처럼 닫아 선택을 폐기하지 않는다(#092 리뷰).
  // 축은 배경 버전 하나다(ADR-067 결정 4) — 월드팩은 승격이 다시 만든다.
  const repin: FormEventHandler<HTMLFormElement> = (event) => {
    event.preventDefault();
    if (!selectedVersion) return;
    void saveDefinition({ map_version_id: selectedVersion }, t('detail.repin.done')).then((ok) => {
      if (ok) onClose();
    });
  };

  return (
    <FormDialogFrame
      open={open}
      narrow
      title={t('detail.repin.title')}
      subtitle={current ? t('detail.repin.subtitle', { name: mapName ?? '', version: current.version_no }) : mapName}
      onSubmit={repin}
      onClose={onClose}
      submitLabel={t('detail.repin.submit')}
      submitDisabled={!selectedVersion}
    >
      <TextField
        select
        fullWidth
        label={t('detail.repin.mapVersion')}
        value={selectedVersion}
        onChange={(e) => setPicked(e.target.value)}
        // 잠긴 제출의 사유 — 고를 수 있는 버전이 없다(규칙 4).
        helperText={versions.length > 0 && !latest ? t('detail.repin.noNewer') : undefined}
        inputProps={{ 'data-testid': 'repin-map-version' }}
      >
        {versions.length === 0 && (
          <MenuItem value="" disabled>
            {t('solutions.form.noMapVersions')}
          </MenuItem>
        )}
        {versions.map((v, index) => (
          <MenuItem key={v.id} value={v.id} disabled={v.id === solution.map_version_id}>
            v{v.version_no} · {formatDate(v.created_at)}
            {v.id === solution.map_version_id
              ? ` (${t('detail.repin.current')})`
              : index === 0
                ? ` (${t('detail.repin.latest')})`
                : ''}
          </MenuItem>
        ))}
      </TextField>
      {/* 고른 버전 = 지금 고른 값의 사실만(시안) — 월드팩 안내는 이 선택에 딸린 결과라 여기 선다. */}
      {selected && (
        <Box sx={{ px: 1.5, py: 1, borderRadius: 1, bgcolor: 'probe.bgSubtle' }} data-testid="repin-selected">
          <Typography variant="caption" color="text.secondary" component="div">
            {t('detail.repin.selected')}
          </Typography>
          <Typography variant="body2">
            {t('detail.repin.selectedValue', {
              version: selected.version_no,
              date: formatDate(selected.created_at),
            })}
            {selected.created_by_name ? ` · ${selected.created_by_name}` : ''} · {originLabel(originOf(selected), tc)} ·{' '}
            {t('detail.repin.caption')}
          </Typography>
        </Box>
      )}
    </FormDialogFrame>
  );
}
