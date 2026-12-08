import { DuotoneBookBookmark } from '../../../components/MinimalIcons';
import { ActionButton, Field, SurfaceCard, TextInput } from '../../../components/ui';
import { useWrongBookThreshold } from '../hooks/useWrongBookThreshold';

const ThresholdSection = ({ embedded = false }: { embedded?: boolean }) => {
  const {
    wrongBookThreshold,
    setWrongBookThreshold,
    savingWrongBook,
    handleSaveWrongBookThreshold,
  } = useWrongBookThreshold();

  const body = (
    <>
      {embedded ? (
        <p className="mb-4 text-xs leading-5 text-gray-500 dark:text-gray-400">
          错题本会记录练习中答错的题目。答对次数达到阈值后，该题会自动从错题本移除。
        </p>
      ) : (
        <div className="mb-4 flex items-start gap-3">
          <DuotoneBookBookmark
            size={22}
            className="mt-0.5 shrink-0 text-gray-600 dark:text-gray-400"
          />
          <div>
            <h2 className="text-base font-bold text-gray-900 dark:text-white">错题本设置</h2>
            <p className="mt-1 max-w-3xl text-xs leading-5 text-gray-500 dark:text-gray-400">
              错题本会记录练习中答错的题目。答对次数达到阈值后，该题会自动从错题本移除。
            </p>
          </div>
        </div>
      )}

      <div className="flex max-w-xl flex-wrap items-end gap-3">
        <div className="min-w-[200px] flex-1">
          <Field label="自动移除阈值（1–999 整数，单位：答对次数）">
            <TextInput
              type="number"
              min={1}
              max={999}
              step={1}
              value={wrongBookThreshold}
              onChange={(e) => setWrongBookThreshold(e.target.value)}
            />
          </Field>
        </div>

        <ActionButton
          onClick={handleSaveWrongBookThreshold}
          disabled={savingWrongBook}
          loading={savingWrongBook}
        >
          保存设置
        </ActionButton>
      </div>
    </>
  );

  return embedded ? <div>{body}</div> : <SurfaceCard padding="p-6">{body}</SurfaceCard>;
};

export default ThresholdSection;
