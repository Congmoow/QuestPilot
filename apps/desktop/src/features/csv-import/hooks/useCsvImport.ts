import { useEffect, useState } from 'react';
import { useNavigate, useSearch } from '@tanstack/react-router';
import { useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import {
  downloadCsvTemplate,
  getFileIcon,
  getQuestionBankById,
  importQuestions,
  parseCsvFile,
  parseIngestFile,
  selectCsvFile,
  selectIngestFile,
} from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import type { ImportResult, ParseResult, QuestionBank } from '../../../api';
import { useQuestionBanks } from '../../../entities/banks/useBanks';
import { isBatchImportDocumentPath, isBatchImportSupportedPath } from '../../../lib/documentUpload';
import { syncBankKnowledgeInBackground } from '../../knowledge/autoClassify';

type UploadStatus = 'idle' | 'uploading' | 'parsing' | 'parsed' | 'importing' | 'success' | 'error';

export const useCsvImport = () => {
  const { bankId: bankIdFromUrl } = useSearch({ from: '/csv-import' });
  const navigate = useNavigate();
  const qc = useQueryClient();
  const { banks, fetchBanks } = useQuestionBanks();

  const [manualBankId, setManualBankId] = useState<number | null>(null);
  const selectedBankId = manualBankId ?? bankIdFromUrl ?? (banks.length === 1 ? banks[0].id : null);
  const setSelectedBankId = (id: number | null) => setManualBankId(id);
  const [file, setFile] = useState<{ name: string; path: string } | null>(null);
  const [fileIconState, setFileIconState] = useState<{ key: string; url: string } | null>(null);
  const [filePath, setFilePath] = useState<string | null>(null);
  const [uploadStatus, setUploadStatus] = useState<UploadStatus>('idle');
  const [parseResult, setParseResult] = useState<ParseResult | null>(null);
  const [importResult, setImportResult] = useState<ImportResult | null>(null);
  const [errorMessage, setErrorMessage] = useState('');
  const [fetchedBank, setFetchedBank] = useState<QuestionBank | null>(null);
  const [downloading, setDownloading] = useState(false);
  const [draggingCsv, setDraggingCsv] = useState(false);

  const matchedBank = selectedBankId ? (banks.find((b) => b.id === selectedBankId) ?? null) : null;
  const bank = selectedBankId
    ? (matchedBank ?? (fetchedBank?.id === selectedBankId ? fetchedBank : null))
    : null;

  useEffect(() => {
    if (!selectedBankId || matchedBank) return;
    let active = true;
    getQuestionBankById(selectedBankId)
      .then((res) => {
        if (active) setFetchedBank(res);
      })
      .catch(console.error);
    return () => {
      active = false;
    };
  }, [selectedBankId, matchedBank]);

  // 支持将 .csv 文件直接拖入窗口
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;

    void import('@tauri-apps/api/webview')
      .then(({ getCurrentWebview }) =>
        getCurrentWebview().onDragDropEvent((event) => {
          const payload = event.payload;
          if (payload.type === 'enter' || payload.type === 'over') {
            setDraggingCsv(true);
            return;
          }
          if (payload.type === 'leave') {
            setDraggingCsv(false);
            return;
          }
          setDraggingCsv(false);
          const supportedPath = payload.paths?.find((p) => isBatchImportSupportedPath(p));
          if (!supportedPath) {
            setErrorMessage('请拖入 .csv / .docx / .doc / .pdf / .xlsx / .xls 格式的文件');
            return;
          }
          const fileName = supportedPath.split(/[/\\]/).pop() || supportedPath;
          setFile({ name: fileName, path: supportedPath });
          setFilePath(supportedPath);
          setUploadStatus('idle');
          setParseResult(null);
          setImportResult(null);
          setErrorMessage('');
        }),
      )
      .then((cleanup) => {
        if (cancelled) cleanup();
        else unlisten = cleanup;
      })
      .catch(() => {
        // 非 Tauri 环境忽略
      });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const handleDownloadTemplate = async () => {
    setDownloading(true);
    setErrorMessage('');
    try {
      const result = await downloadCsvTemplate();
      if (result.success) {
        toast.success('CSV 导入模板已保存');
      } else if (!result.canceled) {
        setErrorMessage('下载模板失败');
        toast.error('下载模板失败');
      }
    } catch (error) {
      const msg = error instanceof Error ? error.message : '下载模板失败';
      setErrorMessage(msg);
      toast.error(msg);
    } finally {
      setDownloading(false);
    }
  };

  const handleSelectFile = async () => {
    setErrorMessage('');
    try {
      const result = await selectCsvFile();
      if (result.success && result.filePath) {
        const fileName = result.filePath.split(/[/\\]/).pop() || result.filePath;
        setFile({ name: fileName, path: result.filePath });
        setFilePath(result.filePath);
        setUploadStatus('idle');
        setParseResult(null);
        setImportResult(null);
      }
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : '选择文件失败');
    }
  };

  const handleSelectDocumentFile = async () => {
    setErrorMessage('');
    try {
      const result = await selectIngestFile();
      if (result.success && result.filePath) {
        const fileName = result.filePath.split(/[/\\]/).pop() || result.filePath;
        setFile({ name: fileName, path: result.filePath });
        setFilePath(result.filePath);
        setUploadStatus('idle');
        setParseResult(null);
        setImportResult(null);
      }
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : '选择 Word / PDF / Excel 文档失败');
    }
  };

  const handleParseFile = async () => {
    if (!filePath) return;
    setUploadStatus('parsing');
    setErrorMessage('');
    try {
      if (isBatchImportDocumentPath(filePath)) {
        const ingested = await parseIngestFile(filePath);
        const mapped: ParseResult = {
          valid: ingested.questions as unknown as ParseResult['valid'],
          errors: ingested.errors.map((msg, idx) => ({ row: idx + 1, message: msg })),
          totalRows: ingested.questions.length + ingested.errors.length,
        };
        setParseResult(mapped);
      } else {
        const result = await parseCsvFile(filePath);
        setParseResult(result);
      }
      setUploadStatus('parsed');
    } catch (error) {
      setUploadStatus('error');
      setErrorMessage(error instanceof Error ? error.message : '解析文件失败');
    }
  };

  const handleImport = async () => {
    if (!parseResult || !parseResult.valid || parseResult.valid.length === 0) {
      setErrorMessage('没有可导入的有效题目');
      return;
    }
    if (!selectedBankId) {
      setErrorMessage('请先选择目标题库');
      toast.warning('请先选择目标题库');
      return;
    }
    setUploadStatus('importing');
    setErrorMessage('');
    try {
      const result = await importQuestions(selectedBankId, parseResult.valid);
      setImportResult(result);
      setUploadStatus('success');
      void qc.invalidateQueries({ queryKey: ['questions', selectedBankId] });
      void qc.invalidateQueries({ queryKey: queryKeys.questionBanks.all() });
      void qc.invalidateQueries({ queryKey: ['dashboard'] });
      void fetchBanks();
      if (result.success > 0) {
        void syncBankKnowledgeInBackground(selectedBankId);
      }
      if (result.failed === 0) {
        toast.success(`成功导入 ${result.success} 道题目`);
      } else {
        toast.warning(`导入完成：成功 ${result.success} 道，失败 ${result.failed} 道`);
      }
    } catch (error) {
      setUploadStatus('error');
      setErrorMessage(error instanceof Error ? error.message : '导入失败');
    }
  };

  const fileIconKey = file ? file.path || file.name : null;

  useEffect(() => {
    if (!fileIconKey) return;
    let active = true;
    void getFileIcon(fileIconKey)
      .then((b64) => {
        if (active && b64) {
          setFileIconState({ key: fileIconKey, url: `data:image/png;base64,${b64}` });
        }
      })
      .catch(() => {
        if (active) {
          setFileIconState((prev) => (prev?.key === fileIconKey ? null : prev));
        }
      });
    return () => {
      active = false;
    };
  }, [fileIconKey]);

  const fileIconUrl = fileIconKey && fileIconState?.key === fileIconKey ? fileIconState.url : null;

  const handleReset = () => {
    setFile(null);
    setFilePath(null);
    setUploadStatus('idle');
    setParseResult(null);
    setImportResult(null);
    setErrorMessage('');
  };

  const handleBackToBank = () =>
    void navigate({
      to: '/question-preview',
      search: selectedBankId ? { bankId: selectedBankId } : {},
    });

  return {
    banks,
    bankId: selectedBankId ? String(selectedBankId) : null,
    selectedBankId,
    setSelectedBankId,
    bank,
    file,
    fileIconUrl,
    draggingCsv,
    uploadStatus,
    parseResult,
    importResult,
    errorMessage,
    setErrorMessage,
    downloading,
    handleDownloadTemplate,
    handleSelectFile,
    handleSelectDocumentFile,
    handleParseFile,
    handleImport,
    handleReset,
    handleBackToBank,
  };
};
