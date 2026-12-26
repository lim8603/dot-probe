import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Box, Chip, Link, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { Link as RouterLink } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import EditToggleBar from '../../components/master/EditToggleBar';
import PageGuide from '../../components/layout/PageGuide';
import { ErrorOutline, WarningAmber } from '../../components/icons';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';
import { usePermission } from '../auth/usePermission';
import { notificationEnqueued } from '../ui/uiSlice';
import {
  databaseBody,
  holderOf,
  isDatabaseUrl,
  sameHost,
  showsMask,
  standbyOf,
  type PairDatabases,
  type PairSide,
} from './fleetPairs';
import PairSettingsSection, { type SettingsDraft } from './PairSettingsSection';
import { activeSide, leaseOf, roleOf, sameSettings, type PairSettings, type SideFacts } from './pairSettings';
import { usePairFacts } from './usePairFacts';

type FleetPair = components['schemas']['FleetPair'];

/**
 * Why the server refused a field on a save: `changed` = the stored URL or the host's setting changed
 * after it was read (409), `mask` = its masked password is not the stored one's (422).
 */
type RefusalKind = 'changed' | 'mask';

/** The last refused save: its pair, the fields refused and why. */
interface Refusal {
  pairId: string;
  sides: readonly PairSide[];
  changed: boolean;
}

const settingsTextOf = ({ settings, default_lease_ttl_secs }: FleetPair): SettingsDraft => ({
  ha: settings?.ha ?? '',
  ha_db: settings?.ha_db ?? 'shared',
  lease: String(settings?.lease_ttl_secs ?? default_lease_ttl_secs),
});

const databasesOf = (pair: FleetPair): PairDatabases => ({
  main: pair.main_db?.url ?? '',
  backup: pair.backup_db?.url ?? '',
});

/**
 * The redundant fleet pairs this server witnesses: who holds each pair's lease, how its standby
 * database stands, the solutions that run on it and each host's ledger database. See ADR-082.
 *
 * A pair belongs to no one solution (several may choose the same two installs), so it sits under
 * System rather than in a solution's detail. Adding, removing and setting databases put software
 * on hosts and take the install permission; without it those controls are hidden. A pair a solution
 * runs on, or whose fleet holds the lease, cannot be removed: the server refuses, and the row says
 * why before it does.
 *
 * A database save sends only the fields the edit changed, so it does not put back what another
 * has set since. A save the server refuses (a masked password edited around, or a setting changed
 * elsewhere since it was read) ends the edit and reads the pairs again: the field shows what is
 * stored now and says why the save was refused.
 *
 * The failover settings are edited with the databases and saved on their own route, after them. Saving
 * applies nothing: `PairSettingsSection` shows what each fleet runs on beside what is saved.
 *
 * While a save is out the list and the other pairs stay open. Its answer ends the edit only if that
 * pair is still the one being edited, and a refusal of a pair out of view is said with its name.
 */
export default function FleetPairsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:sw:install');

  const [pairs, setPairs] = useState<FleetPair[]>([]);
  const [loading, setLoading] = useState(true);
  const [listError, setListError] = useState<string | null>(null);
  const load = useCallback(async () => {
    setLoading(true);
    try {
      setPairs(await apiClient.get<FleetPair[]>('/fleet-pairs'));
      setListError(null);
    } catch (error) {
      setListError(error instanceof Error ? error.message : String(error));
    } finally {
      setLoading(false);
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);
  const { selected, selectedId, toggle, select } = useMasterDetailSelection(pairs);
  const replace = (pair: FleetPair) => setPairs((prev) => prev.map((p) => (p.id === pair.id ? pair : p)));
  // A read that began before a save must not put back what the pair was.
  const reread = (pair: FleetPair) =>
    setPairs((prev) => prev.map((p) => (p.id === pair.id && Date.parse(pair.updated_at) >= Date.parse(p.updated_at) ? pair : p)));
  const [facts, refreshFacts] = usePairFacts(selected, reread);

  const deleteBlocked = useCallback(
    (pair: FleetPair) =>
      pair.used_by.length > 0
        ? t('fleetPairs.deleteBlocked.usedBy', { name: pair.used_by[0].name })
        : pair.held
          ? t('fleetPairs.deleteBlocked.held')
          : null,
    [t],
  );

  // Databases, edited inside the detail card.
  const [draft, setDraft] = useState<PairDatabases | null>(null);
  const [settings, setSettings] = useState<SettingsDraft | null>(null);
  const [leaseRefused, setLeaseRefused] = useState(false);
  // What the edit compares against to tell the fields changed: the values read when it began.
  const [base, setBase] = useState<PairDatabases>({ main: '', backup: '' });
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [dbErrors, setDbErrors] = useState<Record<PairSide, boolean>>({ main: false, backup: false });
  const [refused, setRefused] = useState<Refusal | null>(null);
  // The pairs whose save is out: an edit of another pair opened meanwhile is not held as saving, and
  // a second pair's save does not free the first one's edit before its answer comes.
  const [savingFor, setSavingFor] = useState<ReadonlySet<string>>(() => new Set());
  const saving = !!selected && savingFor.has(selected.id);
  const editing = !!selected && editingFor === selected.id && draft !== null;
  // The pair in view when a save is answered: a refusal of a pair out of view is said with its name.
  const shownRef = useRef(selectedId);
  useEffect(() => {
    shownRef.current = selectedId;
  }, [selectedId]);
  const beginEdit = (pair: FleetPair) => {
    setDraft(databasesOf(pair));
    setBase(databasesOf(pair));
    setSettings(settingsTextOf(pair));
    setLeaseRefused(false);
    setDbErrors({ main: false, backup: false });
    setEditingFor(pair.id);
  };
  const cancelEdit = () => {
    setEditingFor(null);
    setDraft(null);
    setSettings(null);
  };
  // A save is answered for its pair: the edit ends only if it is still that pair's.
  const endEditOf = (id: string) => setEditingFor((prev) => (prev === id ? null : prev));
  const save = async () => {
    if (!selected || !draft) return;
    const errors = { main: !isDatabaseUrl(draft.main), backup: !isDatabaseUrl(draft.backup) };
    setDbErrors(errors);
    const next = settingsToSave(selected);
    setLeaseRefused(next === 'refused');
    if (errors.main || errors.backup || next === 'refused') return;
    const body = databaseBody(draft, base);
    const databases = body.main !== undefined || body.backup !== undefined;
    // Nothing changed: nothing to write.
    if (!databases && !next) {
      cancelEdit();
      return;
    }
    const { id, name } = selected;
    setSavingFor((prev) => new Set(prev).add(id));
    // Which of the two routes is out: the databases' refusals are said on their fields.
    let route: 'databases' | 'settings' = 'databases';
    try {
      if (databases) {
        const pair = await apiClient.put<FleetPair>(`/fleet-pairs/${id}/databases`, body);
        replace(pair);
        setRefused((prev) => (prev?.pairId === id ? null : prev));
        // Those are written: should the settings be refused, a second save sends only them.
        if (shownRef.current === id) {
          setDraft(databasesOf(pair));
          setBase(databasesOf(pair));
        }
      }
      if (next) {
        route = 'settings';
        replace(await apiClient.put<FleetPair>(`/fleet-pairs/${id}/settings`, next));
        refreshFacts();
      }
      endEditOf(id);
    } catch (error) {
      const masked = (['main', 'backup'] as const).filter((side) => {
        const sent = body[side];
        return sent ? showsMask(sent.url) : false;
      });
      if (error instanceof ApiError && error.status === 404) {
        dispatch(notificationEnqueued(t('fleetPairs.gone'), 'warning'));
        endEditOf(id);
        void load();
      } else if (route === 'settings') {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      } else if (error instanceof ApiError && error.status === 422 && masked.length > 0) {
        refuse(id, name, masked, false);
      } else if (error instanceof ApiError && error.status === 409) {
        // Only a masked field is held to what was read, but a server may say so of any it was sent.
        const sent = (['main', 'backup'] as const).filter((side) => body[side] !== undefined);
        refuse(id, name, masked.length > 0 ? masked : sent, true);
      } else {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      }
    } finally {
      setSavingFor((prev) => {
        const next = new Set(prev);
        next.delete(id);
        return next;
      });
    }
  };
  /** The settings a save sends: `null` when unchanged or not offered, `refused` for a lease length not taken. */
  const settingsToSave = (pair: FleetPair): PairSettings | null | 'refused' => {
    if (!settings || settings.ha === '' || !pair.main_install_id || !pair.backup_install_id) return null;
    const typed = leaseOf(settings.lease, pair);
    // Off uses no lease and shows no field for one, so a length not taken does not hold the save.
    const lease = typed ?? (settings.ha === 'off' ? (pair.settings?.lease_ttl_secs ?? pair.default_lease_ttl_secs) : null);
    if (lease === null) return 'refused';
    const next: PairSettings = { ha: settings.ha, ha_db: settings.ha_db, lease_ttl_secs: lease };
    return sameSettings(pair.settings, next) ? null : next;
  };
  // The edit kept a mask around a new address (422), or the stored URL or the host's setting changed
  // since it was read (`changed`, 409). The edit ends and the pairs are read again, so each field
  // shows what is stored now and says under it why the save was refused; the person edits again to
  // type the password or check the change.
  const refuse = (id: string, name: string, sides: readonly PairSide[], changed: boolean) => {
    setRefused({ pairId: id, sides, changed });
    endEditOf(id);
    void load();
    if (shownRef.current !== id) {
      dispatch(
        notificationEnqueued(t(changed ? 'fleetPairs.changedAway' : 'fleetPairs.maskRefusedAway', { name }), 'warning'),
      );
    }
  };
  const refusedOf = (side: PairSide): RefusalKind | null =>
    refused && selected && refused.pairId === selected.id && refused.sides.includes(side)
      ? refused.changed
        ? 'changed'
        : 'mask'
      : null;

  // Adding.
  const [adding, setAdding] = useState(false);
  const [add, setAdd] = useState({ name: '', main: '', backup: '' });
  const [addBusy, setAddBusy] = useState(false);
  const [nameTaken, setNameTaken] = useState(false);
  const sameHosts = sameHost(add.main, add.backup);
  const addReady = !!add.name.trim() && !!add.main.trim() && !!add.backup.trim() && !sameHosts;
  const openAdd = () => {
    cancelEdit();
    setAdd({ name: '', main: '', backup: '' });
    setNameTaken(false);
    setAdding(true);
  };
  const submitAdd = async () => {
    if (!addReady) return;
    setAddBusy(true);
    try {
      const pair = await apiClient.post<FleetPair>('/fleet-pairs', {
        name: add.name.trim(),
        main_host: add.main.trim(),
        backup_host: add.backup.trim(),
      });
      setPairs((prev) => [...prev, pair].sort((a, b) => a.name.localeCompare(b.name)));
      setAdding(false);
      select(pair.id);
    } catch (error) {
      if (error instanceof ApiError && error.status === 409) setNameTaken(true);
    } finally {
      setAddBusy(false);
    }
  };

  // Removing.
  const [deleting, setDeleting] = useState<FleetPair | null>(null);
  const [removing, setRemoving] = useState(false);
  const confirmDelete = async () => {
    if (!deleting) return;
    setRemoving(true);
    try {
      await apiClient.del(`/fleet-pairs/${deleting.id}`);
      setPairs((prev) => prev.filter((p) => p.id !== deleting.id));
      if (editingFor === deleting.id) cancelEdit();
    } catch (error) {
      // A solution saved or a fleet took the lease since the list was read: read it again so the
      // row says why.
      if (error instanceof ApiError && error.status === 409) {
        dispatch(notificationEnqueued(t('fleetPairs.deleteRefused'), 'warning'));
        void load();
      }
    } finally {
      setRemoving(false);
      setDeleting(null);
    }
  };

  const columns: GridColDef<FleetPair>[] = useMemo(
    () => [
      // The list fits its fixed width with the row actions; the generation, which tells no pair from
      // another, is read in the detail.
      { field: 'name', headerName: t('fleetPairs.columns.name'), flex: 1, minWidth: 88 },
      {
        field: 'main_host',
        headerName: t('fleetPairs.columns.hosts'),
        flex: 1.1,
        minWidth: 104,
        sortable: false,
        renderCell: ({ row }) => (
          <Stack
            justifyContent="center"
            sx={{ height: '100%', minWidth: 0, fontFamily: MONO_FONT, fontSize: fs.help, lineHeight: 1.35 }}
          >
            <Typography noWrap sx={{ font: 'inherit', fontWeight: 600 }}>
              {row.main_host}
            </Typography>
            <Typography noWrap sx={{ font: 'inherit', color: 'text.secondary' }}>
              {row.backup_host}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'holder_host',
        headerName: t('fleetPairs.columns.holder'),
        flex: 1.1,
        minWidth: 104,
        sortable: false,
        renderCell: ({ row }) => (witnessed(row) ? <Holder pair={row} /> : '—'),
      },
      {
        field: 'standby_db',
        headerName: t('fleetPairs.columns.standbyDb'),
        width: 82,
        sortable: false,
        renderCell: ({ row }) => (witnessed(row) ? <StandbyChip state={row.standby_db} /> : '—'),
      },
    ],
    [t],
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{ title: t('fleetPairs.detail.placeholderTitle') }}
        list={
          <CrudTable
            title={t('fleetPairs.title')}
            titleAdornment={<PageGuide page="fleetPairs" />}
            titleBadge={pairs.length}
            fillHeight
            columns={columns as GridColDef[]}
            rows={pairs}
            loading={loading}
            failure={listError}
            onRetry={() => void load()}
            onRowClick={toggle}
            selectedRowId={selectedId}
            emptyTitle={t('fleetPairs.empty')}
            onAdd={canWrite ? openAdd : undefined}
            onDelete={
              canWrite
                ? (id) => {
                    const pair = pairs.find((p) => p.id === id);
                    if (pair) setDeleting(pair);
                  }
                : undefined
            }
            deleteBlockedReason={(row) => deleteBlocked(row as FleetPair)}
          />
        }
        detail={
          selected ? (
            <Box data-fleet-pair-detail sx={{ height: '100%', minHeight: 0 }}>
              <MasterDetailShell
                title={selected.name}
                titleAdornment={witnessed(selected) ? <StandbyChip state={selected.standby_db} labelled /> : undefined}
                editing={editing}
                // A pair whose save is on its way is not edited again: its late answer would end that edit.
                onEdit={canWrite && !saving ? () => beginEdit(selected) : undefined}
                editLocked={canWrite && saving && !editing ? tc('crud.saving') : undefined}
                attributes={[
                  { label: t('fleetPairs.detail.holder'), value: <Holder pair={selected} last active={activeSide(selected, facts)} /> },
                  { label: t('fleetPairs.detail.generation'), value: String(selected.generation) },
                ]}
                footer={editing ? <EditToggleBar onCancel={cancelEdit} onSave={() => void save()} saving={saving} /> : undefined}
              >
                <Stack spacing={2}>
                  <PairSettingsSection
                    pair={selected}
                    facts={facts}
                    draft={editing && settings ? settings : undefined}
                    leaseRefused={leaseRefused}
                    onDraft={(next) => {
                      setSettings(next);
                      setLeaseRefused(false);
                    }}
                    canOperate={canWrite}
                    onActed={refreshFacts}
                  />
                  <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(240px, 1fr))', gap: 1.5 }}>
                    {(['main', 'backup'] as const).map((side) => (
                      <SideCard
                        key={side}
                        pair={selected}
                        side={side}
                        facts={facts[side]}
                        draft={editing ? draft[side] : undefined}
                        error={dbErrors[side]}
                        refused={refusedOf(side)}
                        onDraft={(value) => {
                          setDraft((prev) => (prev ? { ...prev, [side]: value } : prev));
                          setDbErrors((prev) => ({ ...prev, [side]: false }));
                          setRefused((prev) =>
                            prev && prev.sides.includes(side) ? { ...prev, sides: prev.sides.filter((s) => s !== side) } : prev,
                          );
                        }}
                      />
                    ))}
                  </Box>
                  <Stack spacing={0.75} data-pair-users>
                    <Typography sx={{ fontSize: fs.body, fontWeight: 600, color: 'text.secondary' }}>
                      {t('fleetPairs.detail.usedBy')}
                    </Typography>
                    {selected.used_by.length === 0 ? (
                      <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>{t('fleetPairs.detail.none')}</Typography>
                    ) : (
                      <Stack direction="row" useFlexGap sx={{ flexWrap: 'wrap', columnGap: 1.5, rowGap: 0.5 }}>
                        {selected.used_by.map((user) => (
                          <Link key={user.id} component={RouterLink} to={`/solutions/${user.id}`} underline="hover" sx={{ fontSize: fs.body }}>
                            {user.name}
                          </Link>
                        ))}
                      </Stack>
                    )}
                  </Stack>
                </Stack>
              </MasterDetailShell>
            </Box>
          ) : null
        }
      />

      <FormDialogFrame
        open={adding}
        title={t('fleetPairs.add.title')}
        onSubmit={(e) => {
          e.preventDefault();
          void submitAdd();
        }}
        onClose={() => setAdding(false)}
        busy={addBusy}
        submitLabel={t('fleetPairs.add.submit')}
        submitDisabled={!addReady}
        narrow
      >
        <TextField
          label={t('fleetPairs.add.name')}
          required
          autoFocus
          value={add.name}
          error={nameTaken}
          helperText={nameTaken ? t('fleetPairs.add.nameTaken') : undefined}
          onChange={(e) => {
            setAdd({ ...add, name: e.target.value });
            setNameTaken(false);
          }}
        />
        <TextField
          label={t('fleetPairs.add.mainHost')}
          required
          value={add.main}
          onChange={(e) => setAdd({ ...add, main: e.target.value })}
          slotProps={{ htmlInput: { spellCheck: false, style: { fontFamily: MONO_FONT } } }}
        />
        <TextField
          label={t('fleetPairs.add.backupHost')}
          required
          value={add.backup}
          error={sameHosts}
          helperText={sameHosts ? t('fleetPairs.add.sameHost') : undefined}
          onChange={(e) => setAdd({ ...add, backup: e.target.value })}
          slotProps={{ htmlInput: { spellCheck: false, style: { fontFamily: MONO_FONT } } }}
        />
      </FormDialogFrame>

      <ConfirmDeleteDialog
        open={deleting !== null}
        targetName={deleting?.name ?? ''}
        onConfirm={() => void confirmDelete()}
        onClose={() => setDeleting(null)}
        deleting={removing}
      />
    </Box>
  );
}

/**
 * Whether this server witnesses the pair's lease and so hears of its standby database. On one shared
 * database, or with failover off, it does not, and "unknown" there would read as something wrong.
 */
const witnessed = (pair: FleetPair) =>
  !pair.settings || (pair.settings.ha !== 'off' && pair.settings.ha_db === 'replicated');

/**
 * Who holds the lease, by role and host. With `last`, a pair nobody holds also names who held it
 * last, which is where it starts again.
 *
 * `active` is the side whose fleet itself answers as active: a pair on one shared database holds its
 * lease there, where this server does not see it.
 */
function Holder({ pair, last = false, active = null }: { pair: FleetPair; last?: boolean; active?: PairSide | null }) {
  const { t } = useTranslation('solution');
  const lease = holderOf(pair);
  const holder =
    lease.side === null && active
      ? { side: active, host: active === 'main' ? pair.main_host : pair.backup_host, lastHost: null }
      : lease;
  if (holder.side === null) {
    return (
      <Typography noWrap sx={{ fontSize: fs.body, color: 'probe.textFaint', lineHeight: 'inherit', alignSelf: 'center' }}>
        {last && holder.lastHost ? t('fleetPairs.holder.noneLast', { host: holder.lastHost }) : t('fleetPairs.holder.none')}
      </Typography>
    );
  }
  return (
    <Typography noWrap sx={{ fontSize: fs.body, fontWeight: 600, lineHeight: 'inherit', alignSelf: 'center' }}>
      {t(`fleetPairs.holder.${holder.side}`, { host: holder.host })}
    </Typography>
  );
}

/**
 * How the holder last reported the other host's database. Only a synchronous standby takes over on
 * its own, so "behind" is the one that warns; the word always stands with the colour. The warning
 * icon shows only in the labelled form: the list column is too narrow for it and the word.
 */
function StandbyChip({ state, labelled = false }: { state: string; labelled?: boolean }) {
  const { t } = useTranslation('solution');
  const known = standbyOf(state);
  const word = t(`fleetPairs.standby.${known}`);
  return (
    <Chip
      size="small"
      variant="outlined"
      color={known === 'synchronous' ? 'success' : known === 'behind' ? 'warning' : 'default'}
      icon={labelled && known === 'behind' ? <WarningAmber /> : undefined}
      label={labelled ? t('fleetPairs.standby.labelled', { state: word }) : word}
      title={t('fleetPairs.standby.hint')}
    />
  );
}

/** One host of the pair: its install, whether it holds the lease and its ledger database. */
function SideCard({
  pair,
  side,
  facts,
  draft,
  error,
  refused,
  onDraft,
}: {
  pair: FleetPair;
  side: PairSide;
  facts: SideFacts;
  /** The database URL being edited; `undefined` reads. */
  draft: string | undefined;
  error: boolean;
  /** Why the server refused the field on the last save, or `null`. */
  refused: RefusalKind | null;
  onDraft: (value: string) => void;
}) {
  const { t } = useTranslation('solution');
  const host = side === 'main' ? pair.main_host : pair.backup_host;
  const install = side === 'main' ? pair.main_install_id : pair.backup_install_id;
  const db = side === 'main' ? pair.main_db : pair.backup_db;
  const holds = holderOf(pair).side === side;
  const mono = { fontFamily: MONO_FONT, fontSize: fs.help, overflowWrap: 'anywhere' } as const;
  const refusal = refused
    ? t(refused === 'changed' ? 'fleetPairs.detail.changedMeanwhile' : 'fleetPairs.detail.maskRefused')
    : undefined;
  return (
    <Stack
      data-pair-side={side}
      spacing={1.25}
      sx={{ p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1, minWidth: 0 }}
    >
      <Stack direction="row" alignItems="center" spacing={1}>
        <Typography sx={{ fontSize: fs.body, fontWeight: 600 }}>{t(`fleetPairs.side.${side}`)}</Typography>
        {install && facts.fleet.state !== 'loading' && (
          <Chip size="small" variant="outlined" data-pair-role={roleOf(facts)} label={t(`fleetPairs.role.${roleOf(facts)}`)} />
        )}
        {holds && <Chip size="small" color="primary" label={t('fleetPairs.detail.holds')} />}
      </Stack>
      <Box sx={{ display: 'grid', gridTemplateColumns: '72px minmax(0, 1fr)', columnGap: 1.5, rowGap: 1, alignItems: 'center' }}>
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('fleetPairs.detail.host')}</Typography>
        <Typography sx={{ ...mono, fontWeight: 600 }}>{host}</Typography>
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('fleetPairs.detail.install')}</Typography>
        <Typography data-pair-install sx={{ ...mono, color: install ? 'text.primary' : 'probe.textFaint' }}>
          {install ?? t('fleetPairs.detail.none')}
        </Typography>
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('fleetPairs.detail.db')}</Typography>
        {draft === undefined ? (
          <Stack spacing={0.5} sx={{ minWidth: 0 }}>
            <Typography data-pair-db sx={{ ...mono, color: db ? 'text.primary' : 'probe.textFaint' }}>
              {db?.url ?? '—'}
            </Typography>
            {refusal && (
              <Stack data-pair-refused direction="row" spacing={0.5} sx={{ color: 'error.main' }}>
                <ErrorOutline sx={{ fontSize: 14, mt: 0.25, flex: 'none' }} />
                <Typography sx={{ fontSize: fs.help }}>{refusal}</Typography>
              </Stack>
            )}
          </Stack>
        ) : (
          <TextField
            size="small"
            fullWidth
            value={draft}
            error={error || !!refused}
            helperText={error ? t('fleetPairs.detail.dbInvalid') : refusal}
            placeholder="postgres://"
            onChange={(e) => onDraft(e.target.value)}
            slotProps={{
              htmlInput: {
                'aria-label': t(`fleetPairs.detail.dbLabel.${side}`),
                spellCheck: false,
                style: { fontFamily: MONO_FONT, fontSize: fs.help },
              },
            }}
          />
        )}
      </Box>
    </Stack>
  );
}
