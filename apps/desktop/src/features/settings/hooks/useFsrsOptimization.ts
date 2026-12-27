import { useCallback } from 'react';
import { useState } from 'react';
import { toast } from 'sonner';
import type { FsrsOptimizationResult } from '../../../api';
import { optimizeFsrsParameters } from '../../../api';
import { translateAppError } from '../../../shared/i18n/locale';

export function useFsrsOptimization() {
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<FsrsOptimizationResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const optimize = useCallback(async () => {
    if (busy) return null;
    setBusy(true);
    setError(null);
    try {
      const next = await optimizeFsrsParameters();
      setResult(next);
      return next;
    } catch (cause) {
      const message = translateAppError(cause, 'FSRS 参数优化失败');
      setError(message);
      toast.error(message);
      return null;
    } finally {
      setBusy(false);
    }
  }, [busy]);
  return { busy, result, error, optimize };
}
