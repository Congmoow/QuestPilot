import { useState } from 'react';
import { Sparkles } from 'lucide-react';
import { toast } from 'sonner';
import { optimizeFsrsParameters, type FsrsOptimizationResult } from '../../../api';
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

  const [optimizingFsrs, setOptimizingFsrs] = useState(false);
  const [optResult, setOptResult] = useState<FsrsOptimizationResult | null>(null);

  const handleOptimizeFsrs = async () => {
    setOptimizingFsrs(true);
    try {
      const res = await optimizeFsrsParameters();
      setOptResult(res);
      if (res.sampleCount < 4) {
        toast.info(`当前复习记录仅 ${res.sampleCount} 条，至少累积 4 条后可进一步拟合个性参数`);
      } else {
        toast.success(
          `FSRS-5 参数已优化（样本 ${res.sampleCount} 条，Loss ${(res.initialLoss ?? 0).toFixed(4)} → ${(res.optimizedLoss ?? 0).toFixed(4)}）`,
        );
      }
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'FSRS 参数优化失败');
    } finally {
      setOptimizingFsrs(false);
    }
  };

  const body = (
    <div className="space-y-6">
      <div>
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
      </div>

      <div className="border-t border-gray-200/80 pt-5 dark:border-[#292929]">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 className="text-sm font-semibold text-gray-900 dark:text-gray-100">
              FSRS-5 间隔记忆参数优化
            </h3>
            <p className="mt-1 max-w-xl text-xs leading-5 text-gray-500 dark:text-gray-400">
              基于本地历史作答与复习记录离线拟合 19 维 FSRS-5
              记忆衰减参数，使后续复习提醒更贴合你的遗忘曲线。
            </p>
          </div>
          <ActionButton
            variant="secondary"
            icon={Sparkles}
            loading={optimizingFsrs}
            onClick={() => void handleOptimizeFsrs()}
          >
            一键优化 FSRS 参数
          </ActionButton>
        </div>
        {optResult && (
          <div className="mt-3 rounded-lg border border-gray-200/80 bg-gray-50/70 px-3.5 py-2.5 text-xs text-gray-600 dark:border-[#292929] dark:bg-[#121212] dark:text-gray-300">
            已完成本地拟合 · 样本数 <strong>{optResult.sampleCount}</strong> 条 · Log-Loss：{' '}
            <strong>{(optResult.initialLoss ?? 0).toFixed(4)}</strong> →{' '}
            <strong className="text-emerald-600 dark:text-emerald-400">
              {(optResult.optimizedLoss ?? 0).toFixed(4)}
            </strong>
          </div>
        )}
      </div>
    </div>
  );

  return embedded ? <div>{body}</div> : <SurfaceCard padding="p-6">{body}</SurfaceCard>;
};

export default ThresholdSection;
