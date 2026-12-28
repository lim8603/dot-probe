import { useTranslation } from 'react-i18next';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import BlankOrFileAddDialog from './BlankOrFileAddDialog';
import { PackFileError, parsePackFile } from './workInstructionMeta';

type PackDetail = components['schemas']['PackDetail'];

/**
 * Work instruction "+ Add" dialog.
 *
 * A file is JSON in a shape the server returns (`PackDetail`, `UpsertPack` or a bare step array);
 * its steps are loaded, and its name fills an empty name field. Either way one
 * `POST /work-instructions` creates the pack. The server has no pack file contract, so import is a
 * client-side round trip (a zip pack format is not defined).
 */
export default function WorkInstructionAddDialog({
  open,
  onClose,
  onCreated,
}: {
  open: boolean;
  onClose: () => void;
  onCreated: (created: PackDetail) => void;
}) {
  const { t } = useTranslation('solution');
  return (
    <BlankOrFileAddDialog
      open={open}
      onClose={onClose}
      onCreated={onCreated}
      text={{
        title: t('workInstructions.create.title'),
        source: t('workInstructions.add.source'),
        sourceBlank: t('workInstructions.add.sourceBlank'),
        sourceFile: t('workInstructions.add.sourceFile'),
        name: t('workInstructions.create.name'),
        namePlaceholder: t('workInstructions.add.namePlaceholder'),
        nameRequired: t('workInstructions.validation.required'),
        file: t('workInstructions.add.file'),
        foot: { blank: t('workInstructions.add.blankFoot'), file: t('workInstructions.add.fileFoot') },
      }}
      testId="work-instruction-file-input"
      parse={parsePackFile}
      fileProblem={(error) => (error instanceof PackFileError ? t(`workInstructions.add.errors.${error.problem}`) : null)}
      facts={(parsed) => [t('workInstructions.add.stepCount', { count: parsed.steps.length })]}
      create={(fields, parsed) =>
        apiClient.post<PackDetail>('/work-instructions', {
          name: fields.name,
          steps: parsed ? parsed.steps : [],
          organization_id: fields.organizationId,
        })
      }
    />
  );
}
