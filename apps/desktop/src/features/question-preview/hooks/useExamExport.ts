import { useCallback, useState } from 'react';
import { toast } from 'sonner';
import { exportAnkiApkg, exportTypesetBank, previewTypesetBank } from '../../../api';
import type { TypesetExportFormat, TypesetExportOptions, TypesetPreview } from '../../../api';
import { translateAppError } from '../../../shared/i18n/locale';

export type ExamExportRequest = Omit<TypesetExportOptions, 'format'>;

export function buildExamExportOptions(
  request: ExamExportRequest,
  format: TypesetExportFormat | null,
): TypesetExportOptions {
  return { ...request, format };
}

export function useExamExport() {
  const [busyFormat, setBusyFormat] = useState<string | null>(null);
  const [preview, setPreview] = useState<TypesetPreview | null>(null);
  const [error, setError] = useState<string | null>(null);

  const previewExam = useCallback(async (options: TypesetExportOptions) => {
    setBusyFormat('preview');
    setError(null);
    try {
      const result = await previewTypesetBank(options);
      setPreview(result);
      return result;
    } catch (cause) {
      const message = translateAppError(cause, '生成排版预览失败');
      setError(message);
      toast.error(message);
      return null;
    } finally {
      setBusyFormat(null);
    }
  }, []);

  const exportExam = useCallback(async (options: TypesetExportOptions) => {
    setBusyFormat(options.format ?? 'export');
    setError(null);
    try {
      const result = await exportTypesetBank(options);
      if (result.success) {
        toast.success(`已导出 ${result.count ?? ''} 道题目到 ${result.filePath ?? '目标文件'}`);
      }
      return result;
    } catch (cause) {
      const message = translateAppError(cause, '导出试卷失败');
      setError(message);
      toast.error(message);
      return null;
    } finally {
      setBusyFormat(null);
    }
  }, []);

  const exportAnki = useCallback(async (bankId: number) => {
    setBusyFormat('apkg');
    setError(null);
    try {
      const result = await exportAnkiApkg(bankId);
      if (result.success) toast.success(`已导出 Anki 牌组（${result.count ?? 0} 张卡片）`);
      return result;
    } catch (cause) {
      const message = translateAppError(cause, '导出 Anki .apkg 失败');
      setError(message);
      toast.error(message);
      return null;
    } finally {
      setBusyFormat(null);
    }
  }, []);

  return {
    busyFormat,
    preview,
    error,
    previewExam,
    exportExam,
    exportAnki,
  };
}
