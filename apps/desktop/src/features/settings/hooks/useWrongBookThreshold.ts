import { useEffect, useState } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import api from '../../../api';
import { queryKeys } from '../../../api/queryKeys';

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

export const useWrongBookThreshold = () => {
  const qc = useQueryClient();
  const [wrongBookThreshold, setWrongBookThreshold] = useState('3');
  const [savingWrongBook, setSavingWrongBook] = useState(false);

  useEffect(() => {
    const load = async () => {
      try {
        const threshold = await api.settings.getWrongBookThreshold();
        setWrongBookThreshold(String(threshold || 3));
      } catch (error) {
        console.error('加载错题本阈值失败:', error);
      }
    };
    load();
  }, []);

  const handleSaveWrongBookThreshold = async () => {
    const trimmed = wrongBookThreshold.trim();
    const parsed = Number(trimmed);
    if (!trimmed || !Number.isInteger(parsed) || parsed < 1 || parsed > 999) {
      toast.error('阈值必须是 1 到 999 之间的整数');
      return;
    }

    setSavingWrongBook(true);
    try {
      await api.settings.setWrongBookThreshold(parsed);
      setWrongBookThreshold(String(parsed));
      await qc.invalidateQueries({ queryKey: queryKeys.settings.wrongBookThreshold() });
      toast.success(`错题本自动移除阈值已保存（答对 ${parsed} 次）`);
    } catch (error) {
      console.error('保存错题本阈值失败:', error);
      toast.error(errorMessage(error, '保存错题本阈值失败'));
    } finally {
      setSavingWrongBook(false);
    }
  };

  return {
    wrongBookThreshold,
    setWrongBookThreshold,
    savingWrongBook,
    handleSaveWrongBookThreshold,
  };
};
