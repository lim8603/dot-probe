import { Alert, Button, Chip, FormControlLabel, Stack, Switch, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { parseCellArray } from './cellArray';
import { type EquipmentPort, nextPortKey, summarizePorts } from './equipmentPortList';

/**
 * 설비 개체의 **포트 절**(ADR-066 Amendment 2 · 시안 `EquipMasterDetail` #194) — 개체가
 * 소유하는 포트 목록. 행 = 키 · 별칭 · 단 · 통신 ID · 「사용」, 편집 모드에서 「+ 포트」와
 * 행 「삭제」. 타입 배열과 개수가 어긋나면 띠가 선다(개체 목록이 정본). 고장은 「사용」을
 * 끄는 것이지 지우는 것이 아니다 — 지우면 이 개체를 가리키는 배치의 접점도 풀린다.
 */
export default function EquipmentPortsField({
  value,
  onChange,
  editable,
  typePorts,
  typeName,
}: {
  value: EquipmentPort[];
  onChange: (next: EquipmentPort[]) => void;
  editable: boolean;
  /** 타입의 포트 배열(`EquipmentType.ports`) — 어긋남 판정에만 쓴다. */
  typePorts: unknown;
  typeName: string;
}) {
  const { t } = useTranslation('solution');
  const typeCount = parseCellArray(typePorts).cells.length;
  const mismatch = typeCount !== value.length;

  const patch = (index: number, next: Partial<EquipmentPort>) =>
    onChange(value.map((p, i) => (i === index ? { ...p, ...next } : p)));

  return (
    <Stack spacing={1} data-testid="equipment-ports">
      <Stack direction="row" alignItems="center" spacing={1}>
        <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
          {t('equipments.instances.ports.title')}
        </Typography>
        <Chip size="small" variant="outlined" label={summarizePorts(value, t)} sx={{ height: 20, fontSize: 11.5 }} />
        <Stack sx={{ flex: 1 }} />
        {editable && (
          <Button
            size="small"
            variant="outlined"
            onClick={() => onChange([...value, { id: nextPortKey(value), enabled: true }])}
          >
            + {t('equipments.instances.ports.add')}
          </Button>
        )}
      </Stack>
      <Typography variant="caption" color="text.secondary">
        {t('equipments.instances.ports.seedHint', { type: typeName })}
      </Typography>
      {mismatch && (
        <Alert severity="warning" variant="outlined" sx={{ py: 0 }}>
          {t('equipments.instances.ports.mismatch', { typeCount, count: value.length })}
        </Alert>
      )}
      {value.length === 0 ? (
        <Typography variant="body2" color="text.disabled">
          {t('equipments.instances.ports.empty')}
        </Typography>
      ) : (
        value.map((port, index) => (
          <Stack
            key={port.id}
            direction="row"
            alignItems="center"
            spacing={1}
            data-testid="equipment-port-row"
            sx={{ opacity: port.enabled === false ? 0.6 : 1 }}
          >
            <Typography
              variant="body2"
              sx={{ minWidth: 56, fontFamily: 'monospace', textDecoration: port.enabled === false ? 'line-through' : 'none' }}
            >
              {port.id}
            </Typography>
            <TextField
              size="small"
              label={t('equipments.instances.ports.alias')}
              value={port.label ?? ''}
              disabled={!editable}
              onChange={(e) => patch(index, { label: e.target.value || null })}
              sx={{ flex: 1 }}
            />
            <TextField
              size="small"
              type="number"
              label={t('equipments.instances.ports.level')}
              value={port.level ?? ''}
              disabled={!editable}
              inputProps={{ step: 1 }}
              onChange={(e) => patch(index, { level: e.target.value === '' ? null : Math.trunc(Number(e.target.value)) })}
              sx={{ width: 72 }}
            />
            <TextField
              size="small"
              label={t('equipments.instances.ports.commId')}
              value={port.comm_id ?? ''}
              disabled={!editable}
              onChange={(e) => patch(index, { comm_id: e.target.value.trim() || null })}
              sx={{ width: 130 }}
            />
            <FormControlLabel
              sx={{ mr: 0 }}
              control={
                <Switch
                  size="small"
                  checked={port.enabled !== false}
                  disabled={!editable}
                  onChange={(e) => patch(index, { enabled: e.target.checked })}
                />
              }
              label={t('equipments.instances.ports.use')}
            />
            {editable && (
              <Button
                size="small"
                color="error"
                variant="text"
                sx={{ minWidth: 0 }}
                onClick={() => onChange(value.filter((_, i) => i !== index))}
              >
                {t('equipments.instances.ports.remove')}
              </Button>
            )}
          </Stack>
        ))
      )}
      {editable && (
        <Typography variant="caption" color="text.disabled">
          {t('equipments.instances.ports.removeHint')}
        </Typography>
      )}
    </Stack>
  );
}
