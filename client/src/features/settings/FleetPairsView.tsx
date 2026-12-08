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
import { WarningAmber } from '../../components/icons';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';
import { usePermission } from '../auth/usePermission';
import { notificationEnqueued } from '../ui/uiSlice';
import {
  databaseBody,
  holderOf,
  isDatabaseUrl,
  rebaseDraft,
  sameHost,
  showsMask,
  standbyOf,
  type PairDatabases,
  type PairSide,
} from './fleetPairs';

type FleetPair = components['schemas']['FleetPair'];

/**
 * A field the server refused on a save: `changed` = the host's setting changed after the server read
 * it (409), otherwise its masked password is not the stored one's (422). `now` = the URL stored
 * now, read again after the refusal ('' = none), or `undefined` when it could not be read.
 */
interface MaskRefusal {
  changed: boolean;
  now: string | undefined;
}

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
 * has set since. A field whose masked password the server refuses (edited around the mask, or
 * changed elsewhere since it was read) keeps what was typed and says the stored URL now.
 *
 * A save is answered for the edit it was sent from. While it is out the list and the other pairs
 * stay open, so another edit may have begun by the time it lands; the answer then leaves that edit
 * as it is, and a refusal is said with the pair's name instead.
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
  // What the edit compares against to tell the fields changed: the values read when it began, or
  // when the pair was read again mid-edit.
  const [base, setBase] = useState<PairDatabases>({ main: '', backup: '' });
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [dbErrors, setDbErrors] = useState<Record<PairSide, boolean>>({ main: false, backup: false });
  const [refused, setRefused] = useState<Record<PairSide, MaskRefusal | null>>({ main: null, backup: null });
  // Every edit begun or left takes a new number; a save answered later acts on the edit only while
  // its number still holds.
  const editSeqRef = useRef(0);
  const [editSeq, setEditSeq] = useState(0);
  const nextEdit = () => {
    editSeqRef.current += 1;
    setEditSeq(editSeqRef.current);
  };
  // The edit whose save is out, so an edit opened meanwhile is not held as saving.
  const [savingEdit, setSavingEdit] = useState<number | null>(null);
  const saving = savingEdit === editSeq;
  const editing = !!selected && editingFor === selected.id && draft !== null;
  const beginEdit = (pair: FleetPair) => {
    nextEdit();
    setDraft(databasesOf(pair));
    setBase(databasesOf(pair));
    setDbErrors({ main: false, backup: false });
    setRefused({ main: null, backup: null });
    setEditingFor(pair.id);
  };
  const cancelEdit = () => {
    nextEdit();
    setEditingFor(null);
    setDraft(null);
  };
  const save = async () => {
    if (!selected || !draft) return;
    const errors = { main: !isDatabaseUrl(draft.main), backup: !isDatabaseUrl(draft.backup) };
    setDbErrors(errors);
    if (errors.main || errors.backup) return;
    const body = databaseBody(draft, base);
    // Nothing changed: nothing to write.
    if (body.main === undefined && body.backup === undefined) {
      cancelEdit();
      return;
    }
    const { id, name } = selected;
    const seq = editSeqRef.current;
    const current = () => editSeqRef.current === seq;
    setSavingEdit(seq);
    try {
      replace(await apiClient.put<FleetPair>(`/fleet-pairs/${id}/databases`, body));
      if (current()) cancelEdit();
    } catch (error) {
      const masked = (['main', 'backup'] as const).filter((side) => {
        const sent = body[side];
        return sent ? showsMask(sent.url) : false;
      });
      if (error instanceof ApiError && error.status === 404) {
        dispatch(notificationEnqueued(t('fleetPairs.gone'), 'warning'));
        if (current()) cancelEdit();
        void load();
      } else if (error instanceof ApiError && error.status === 422 && masked.length > 0) {
        await refuseMasked(id, name, draft, base, masked, false, current);
      } else if (error instanceof ApiError && error.status === 409) {
        // Only a masked field is held to what was read, but a server may say so of any it was sent.
        const sent = (['main', 'backup'] as const).filter((side) => body[side] !== undefined);
        await refuseMasked(id, name, draft, base, masked.length > 0 ? masked : sent, true, current);
      } else {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      }
    } finally {
      setSavingEdit((prev) => (prev === seq ? null : prev));
    }
  };
  // The server took the stored URL as changed since it was read, the edit kept a mask around a new
  // address, or the host's setting changed while the server wrote it (`changed`). The pair is read
  // again: untouched fields follow what is stored now, the refused ones keep what was typed and say
  // what is stored now, so the person types the password over it or saves again. When another edit
  // began while the pair was read, that edit is left alone and the refusal is said with the pair's
  // name.
  const refuseMasked = async (
    id: string,
    name: string,
    typed: PairDatabases,
    read: PairDatabases,
    sides: readonly PairSide[],
    changed: boolean,
    current: () => boolean,
  ) => {
    const away = () =>
      dispatch(
        notificationEnqueued(t(changed ? 'fleetPairs.changedAway' : 'fleetPairs.maskRefusedAway', { name }), 'warning'),
      );
    let now: FleetPair | undefined;
    try {
      const list = await apiClient.get<FleetPair[]>('/fleet-pairs');
      setPairs(list);
      now = list.find((p) => p.id === id);
      if (!current()) {
        away();
        return;
      }
      if (!now) {
        dispatch(notificationEnqueued(t('fleetPairs.gone'), 'warning'));
        cancelEdit();
        return;
      }
      const next = rebaseDraft(typed, read, databasesOf(now));
      setDraft(next.draft);
      setBase(next.base);
    } catch {
      // Unread, the edit stands as it was; the field still says why it was refused.
      if (!current()) {
        away();
        return;
      }
    }
    const stored = now ? databasesOf(now) : undefined;
    setRefused((prev) => {
      const next = { ...prev };
      for (const side of sides) next[side] = { changed, now: stored?.[side] };
      return next;
    });
  };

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
        renderCell: ({ row }) => <Holder pair={row} />,
      },
      {
        field: 'standby_db',
        headerName: t('fleetPairs.columns.standbyDb'),
        width: 82,
        sortable: false,
        renderCell: ({ row }) => <StandbyChip state={row.standby_db} />,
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
                titleAdornment={<StandbyChip state={selected.standby_db} labelled />}
                editing={editing}
                onEdit={canWrite ? () => beginEdit(selected) : undefined}
                attributes={[
                  { label: t('fleetPairs.detail.holder'), value: <Holder pair={selected} last /> },
                  { label: t('fleetPairs.detail.generation'), value: String(selected.generation) },
                ]}
                footer={editing ? <EditToggleBar onCancel={cancelEdit} onSave={() => void save()} saving={saving} /> : undefined}
              >
                <Stack spacing={2}>
                  <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(240px, 1fr))', gap: 1.5 }}>
                    {(['main', 'backup'] as const).map((side) => (
                      <SideCard
                        key={side}
                        pair={selected}
                        side={side}
                        draft={editing ? draft[side] : undefined}
                        error={dbErrors[side]}
                        refused={refused[side]}
                        onDraft={(value) => {
                          setDraft((prev) => (prev ? { ...prev, [side]: value } : prev));
                          setDbErrors((prev) => ({ ...prev, [side]: false }));
                          setRefused((prev) => ({ ...prev, [side]: null }));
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
 * Who holds the lease, by role and host. With `last`, a pair nobody holds also names who held it
 * last, which is where it starts again.
 */
function Holder({ pair, last = false }: { pair: FleetPair; last?: boolean }) {
  const { t } = useTranslation('solution');
  const holder = holderOf(pair);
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
  draft,
  error,
  refused,
  onDraft,
}: {
  pair: FleetPair;
  side: PairSide;
  /** The database URL being edited; `undefined` reads. */
  draft: string | undefined;
  error: boolean;
  /** The server refused the field on the last save: its masked password, or a setting changed meanwhile. */
  refused: MaskRefusal | null;
  onDraft: (value: string) => void;
}) {
  const { t } = useTranslation('solution');
  const host = side === 'main' ? pair.main_host : pair.backup_host;
  const install = side === 'main' ? pair.main_install_id : pair.backup_install_id;
  const db = side === 'main' ? pair.main_db : pair.backup_db;
  const holds = holderOf(pair).side === side;
  const mono = { fontFamily: MONO_FONT, fontSize: fs.help, overflowWrap: 'anywhere' } as const;
  return (
    <Stack
      data-pair-side={side}
      spacing={1.25}
      sx={{ p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1, minWidth: 0 }}
    >
      <Stack direction="row" alignItems="center" spacing={1}>
        <Typography sx={{ fontSize: fs.body, fontWeight: 600 }}>{t(`fleetPairs.side.${side}`)}</Typography>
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
          <Typography data-pair-db sx={{ ...mono, color: db ? 'text.primary' : 'probe.textFaint' }}>
            {db?.url ?? '—'}
          </Typography>
        ) : (
          <TextField
            size="small"
            fullWidth
            value={draft}
            error={error || !!refused}
            helperText={
              error
                ? t('fleetPairs.detail.dbInvalid')
                : refused
                  ? refused.now === undefined
                    ? t(refused.changed ? 'fleetPairs.detail.changedMeanwhile' : 'fleetPairs.detail.maskRefused')
                    : t(refused.changed ? 'fleetPairs.detail.changedMeanwhileNow' : 'fleetPairs.detail.maskRefusedNow', {
                        url: refused.now || t('fleetPairs.detail.none'),
                      })
                  : undefined
            }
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
