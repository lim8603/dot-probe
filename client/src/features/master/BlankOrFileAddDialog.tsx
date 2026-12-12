import { useState } from 'react';
import { TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import FilePickField from '../../components/master/FilePickField';
import SourceChoice from '../../components/master/SourceChoice';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';

/** What a file holds for the dialog: a name (and description) that fill empty fields. */
interface ParsedFile {
  name: string | null;
  description?: string | null;
}

/** The fields as typed, trimmed; an empty description or organization is `null`. */
export interface BlankOrFileFields {
  name: string;
  description: string | null;
  organizationId: string | null;
}

/** The words of one screen's dialog, already translated. */
export interface BlankOrFileText {
  title: string;
  source: string;
  sourceBlank: string;
  sourceFile: string;
  name: string;
  namePlaceholder: string;
  nameRequired: string;
  file: string;
  /** The footer note per source; none is shown for a source left out. */
  foot: { blank?: string; file?: string };
  /** A description field, filled from the file when empty; left out, there is none. */
  description?: { label: string; placeholder: string };
}

/**
 * "+ Add" dialog that starts a record blank or from a JSON file.
 *
 * The first row picks the source; blank is the default, on the left, and a file is chosen when there
 * is one. A file is read here: its name (and description) fill empty fields, and its content goes
 * with the create request. A file that cannot be read says why on the file field.
 *
 * @param parse - Reads the file's text; throws when it is not a file this screen takes.
 * @param fileProblem - Words for a known parse failure; `null` falls back to the error's message.
 * @param facts - The one-line summary under the picked file (the step count).
 * @param create - Sends the create request; `parsed` is `null` for a blank source.
 */
export default function BlankOrFileAddDialog<P extends ParsedFile, R>({
  open,
  onClose,
  onCreated,
  text,
  testId,
  parse,
  fileProblem,
  facts,
  create,
}: {
  open: boolean;
  onClose: () => void;
  onCreated: (created: R) => void;
  text: BlankOrFileText;
  /** `data-testid` of the file field. */
  testId: string;
  parse: (fileText: string) => P;
  fileProblem: (error: unknown) => string | null;
  facts: (parsed: P) => string[];
  create: (fields: BlankOrFileFields, parsed: P | null) => Promise<R>;
}) {
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();

  const [source, setSource] = useState<'file' | 'blank'>('blank');
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [organizationId, setOrganizationId] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [parsed, setParsed] = useState<P | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [submitted, setSubmitted] = useState(false);

  const pickFile = async (picked: File) => {
    setFileError(null);
    try {
      const result = parse(await picked.text());
      setFile(picked);
      setParsed(result);
      if (!name.trim() && result.name) setName(result.name);
      if (text.description && !description.trim() && result.description) setDescription(result.description);
    } catch (error) {
      setFile(null);
      setParsed(null);
      setFileError(fileProblem(error) ?? (error instanceof Error ? error.message : String(error)));
    }
  };

  const nameMissing = !name.trim();
  const canSubmit = !nameMissing && (source === 'blank' || !!parsed);

  const onSubmit = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setSubmitted(true);
    if (!canSubmit) return;
    setBusy(true);
    try {
      const fields = {
        name: name.trim(),
        description: description.trim() || null,
        organizationId: organizationId || null,
      };
      onCreated(await create(fields, source === 'file' ? parsed : null));
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <FormDialogFrame
      narrow
      open={open}
      title={text.title}
      onSubmit={(e) => void onSubmit(e)}
      onClose={onClose}
      busy={busy}
      submitLabel={tc('action.add')}
      submitDisabled={!canSubmit}
      footerCaption={text.foot[source]}
    >
      <SourceChoice
        label={text.source}
        value={source}
        onChange={setSource}
        options={[
          { key: 'blank', label: text.sourceBlank },
          { key: 'file', label: text.sourceFile },
        ]}
      />
      <TextField
        label={text.name}
        value={name}
        onChange={(e) => setName(e.target.value)}
        required
        autoFocus
        error={submitted && nameMissing}
        helperText={submitted && nameMissing ? text.nameRequired : undefined}
        placeholder={text.namePlaceholder}
      />
      {text.description && (
        <TextField
          label={text.description.label}
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          placeholder={text.description.placeholder}
        />
      )}
      <OrganizationSelect
        organizations={orgs.organizations}
        value={organizationId}
        onChange={(value) => setOrganizationId(value ?? '')}
      />
      {source === 'file' && (
        <FilePickField
          label={text.file}
          required
          accept=".json,application/json"
          file={file}
          testId={testId}
          error={fileError}
          onPick={(picked) => void pickFile(picked)}
          facts={parsed && facts(parsed)}
        />
      )}
    </FormDialogFrame>
  );
}
