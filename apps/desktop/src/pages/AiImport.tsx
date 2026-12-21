import {
  useContext,
  useEffect,
  useRef,
  useState,
  type ClipboardEvent,
  type ElementType,
} from 'react';
import { useNavigate } from '@tanstack/react-router';
import {
  Code,
  Eye,
  File,
  FolderOpen,
  Globe,
  ImagePlus,
  Loader2,
  Plus,
  Save,
  ScanText,
  Settings,
  Square,
  Trash2,
  Wand2,
  X,
  ZoomIn,
} from 'lucide-react';
import { toast } from 'sonner';
import ConfirmDialog from '../components/ConfirmDialog';
import Dialog from '../components/Dialog';
import { ThemeContext } from '../components/Layout';
import {
  DuotoneBracketsCurly,
  DuotoneFileText,
  DuotoneMagicWand,
} from '../components/MinimalIcons';
import QuestionEditDialog from '../components/QuestionEditDialog';
import {
  ActionButton,
  AlertBanner,
  DesktopFileIcon,
  JsonEditorPanel,
  PageHeader,
  ParsedQuestionItem,
  ParseEmptyState,
  ParseResultSkeleton,
  SelectInput,
  SegmentedTabs,
  SurfaceCard,
} from '../components/ui';
import { AI_IMPORT_FILE_ACCEPT } from '../lib/documentUpload';
import { TYPE_LABELS } from '../lib/questionLabels';
import {
  useAiImport,
  type AttachedImportImage,
  type ImportMode,
  type ParsedQuestionDraft,
} from '../features/ai-import/hooks/useAiImport';
import { getChunkIndex } from '../features/ai-import/utils/normalize';
import { WebCollectorPanel } from '../features/web-collector/components/WebCollectorPanel';
import { useWebCollector } from '../features/web-collector/hooks/useWebCollector';

const MODE_TABS: Array<{ id: ImportMode; label: string; icon: ElementType }> = [
  { id: 'ai', label: 'AI 智能解析', icon: DuotoneMagicWand },
  { id: 'web', label: '网页采集', icon: Globe },
  { id: 'json', label: 'JSON 批量导入', icon: DuotoneBracketsCurly },
  { id: 'toml', label: 'TOML 批量导入', icon: DuotoneFileText },
];

const AI_PLACEHOLDER = `请粘贴题目内容，例如：

1. 以下哪个是JavaScript的基本数据类型？
A. String
B. Array
C. Object
D. Function
答案：A
解析：String是JavaScript的基本数据类型

2. React是一个前端框架。（判断题）
答案：正确

3. HTML的全称是___。
答案：HyperText Markup Language`;

const JSON_PLACEHOLDER = `[
  {
    "题型": "单选题",
    "题目": "以下哪个是基本数据类型？",
    "选项": ["A. String", "B. Array", "C. Object"],
    "答案": "A",
    "解析": "String 是基本数据类型"
  },
  {
    "题型": "多选题",
    "题目": "请选择正确选项",
    "选项": ["A. xxx", "B. xxx", "C. xxx"],
    "答案": "A|B"
  },
  {
    "题型": "判断题",
    "题目": "React 是前端框架。",
    "答案": "正确"
  },
  {
    "题型": "填空题",
    "题目": "___ 是中国首都",
    "答案": "北京"
  },
  {
    "题型": "简答题",
    "题目": "请简述 MVC。",
    "答案": "..."
  }
]`;

const TOML_PLACEHOLDER = `[[questions]]
type = "单选题"
content = "以下哪个是基本数据类型？"
options = ["A. String", "B. Array", "C. Object"]
answer = "A"
analysis = "String 是基本数据类型"

[[questions]]
type = "多选题"
content = "请选择正确选项"
options = ["A. xxx", "B. xxx", "C. xxx"]
answer = "A|B"

[[questions]]
type = "判断题"
content = "React 是前端框架。"
answer = "正确"

[[questions]]
type = "填空题"
content = "___ 是中国首都"
answer = "北京"

[[questions]]
type = "简答题"
content = "请简述 MVC。"
answer = "..."`;

function formatFileSize(bytes?: number): string | null {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes < 0) return null;
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

const AiImport = () => {
  const navigate = useNavigate();
  const { openSettings } = useContext(ThemeContext);
  const editorRef = useRef<HTMLDivElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const imageInputRef = useRef<HTMLInputElement>(null);
  const [editingDraft, setEditingDraft] = useState<ParsedQuestionDraft | null>(null);
  const [previewImage, setPreviewImage] = useState<AttachedImportImage | null>(null);
  const [clearConfirmOpen, setClearConfirmOpen] = useState(false);

  const {
    banks,
    selectedBankId,
    setSelectedBankId,
    mode,
    inputText,
    setInputText,
    jsonInput,
    setJsonInput,
    tomlInput,
    setTomlInput,
    loadedFile,
    loadedFileIconUrl,
    showFileRawEditor,
    setShowFileRawEditor,
    attachedImages,
    aiInstruction,
    setAiInstruction,
    handleAddImageFiles,
    handleRemoveImage,
    handleRemoveLoadedFile,
    draggingTomlFile,
    draggingOverEditor,
    draggingFilePaths,
    dragPosition,
    fileIconUrl,
    extractingFile,
    parsing,
    streamProgress,
    parsedQuestions,
    error,
    importing,
    importResult,
    hasApiKey,
    apiChecked,
    parseWarnings,
    showParseWarnings,
    setShowParseWarnings,
    handleParse,
    handleStopParsing,
    handleRemoveQuestion,
    handleUpdateQuestion,
    handleImport,
    handleClearCurrent,
    handleJsonParse,
    handleTomlParse,
    handleSelectLocalFile,
    handleModeChange,
    applyExternalQuestions,
    parseAiText,
  } = useAiImport(editorRef);

  const webCollector = useWebCollector({
    hasApiKey,
    onApplyQuestions: applyExternalQuestions,
    onParseRawTextWithAi: parseAiText,
  });

  const currentInput = mode === 'ai' ? inputText : mode === 'json' ? jsonInput : tomlInput;
  const currentPlaceholder =
    mode === 'ai' ? AI_PLACEHOLDER : mode === 'json' ? JSON_PLACEHOLDER : TOML_PLACEHOLDER;
  const currentTitle =
    mode === 'ai' ? '输入题目文本' : mode === 'json' ? '输入 JSON 数据' : '输入 TOML 数据';
  const currentSupportText =
    mode === 'toml'
      ? '拖拽 .toml 文件到左侧编辑区自动解析，也可点击选择文件或直接粘贴'
      : mode === 'json'
        ? '拖拽 .json 文件到左侧编辑区自动解析，也可点击选择文件或直接粘贴'
        : '支持粘贴文本、Ctrl+V 粘贴截图、上传或拖入 Word / PDF / Excel、图片（OCR 识别）及 .md / .txt 文件';
  const currentFileAccept =
    mode === 'toml' ? '.toml' : mode === 'json' ? '.json,application/json' : AI_IMPORT_FILE_ACCEPT;

  const handleOpenFilePicker = () => {
    if (!fileInputRef.current) return;
    fileInputRef.current.value = '';
    fileInputRef.current.click();
  };

  const handleOpenImagePicker = () => {
    if (!imageInputRef.current) return;
    imageInputRef.current.value = '';
    imageInputRef.current.click();
  };

  const handlePasteInAiEditor = (e: ClipboardEvent<HTMLTextAreaElement>) => {
    if (mode !== 'ai') return;
    const clipboardFiles: File[] = [];
    const items = e.clipboardData?.items;
    if (items) {
      for (const item of Array.from(items)) {
        if (item.kind === 'file' && item.type.startsWith('image/')) {
          const f = item.getAsFile();
          if (f) clipboardFiles.push(f);
        }
      }
    }
    if (clipboardFiles.length > 0) {
      e.preventDefault();
      void handleAddImageFiles(clipboardFiles);
    }
  };

  // 支持在「AI 智能解析」页任意位置直接 Ctrl+V 粘贴剪贴板截图
  useEffect(() => {
    if (mode !== 'ai') return;
    const handleWindowPaste = (e: globalThis.ClipboardEvent) => {
      if (editingDraft || previewImage || clearConfirmOpen) return;
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'TEXTAREA' || target.tagName === 'INPUT')) {
        return;
      }
      const items = e.clipboardData?.items;
      if (!items) return;
      const imgs: File[] = [];
      for (const item of Array.from(items)) {
        if (item.kind === 'file' && item.type.startsWith('image/')) {
          const f = item.getAsFile();
          if (f) imgs.push(f);
        }
      }
      if (imgs.length > 0) {
        e.preventDefault();
        void handleAddImageFiles(imgs);
      }
    };
    window.addEventListener('paste', handleWindowPaste);
    return () => window.removeEventListener('paste', handleWindowPaste);
  }, [clearConfirmOpen, editingDraft, handleAddImageFiles, mode, previewImage]);

  const handleEditorChange = (value: string) => {
    if (mode === 'ai') setInputText(value);
    if (mode === 'json') setJsonInput(value);
    if (mode === 'toml') setTomlInput(value);
  };

  useEffect(() => {
    if (!importResult) return;
    if (importResult.failed === 0 && importResult.success > 0) {
      toast.success(`导入成功！共 ${importResult.success} 道题目`, {
        action: selectedBankId
          ? {
              label: '查看题库',
              onClick: () =>
                void navigate({
                  to: '/question-preview',
                  search: selectedBankId ? { bankId: selectedBankId } : {},
                }),
            }
          : undefined,
      });
    } else if (importResult.failed > 0) {
      toast.warning(
        `部分题目导入失败：成功 ${importResult.success} 道，失败 ${importResult.failed} 道（可在右侧直接编辑修正）`,
      );
    }
  }, [importResult, navigate, selectedBankId]);

  const draggedFileName =
    draggingFilePaths.length > 0
      ? (draggingFilePaths[0].split(/[/\\]/).pop() ?? draggingFilePaths[0])
      : null;

  const activeLoadedFile = loadedFile?.mode === mode ? loadedFile : null;
  const showAiAttachmentsView =
    mode === 'ai' && !showFileRawEditor && (attachedImages.length > 0 || Boolean(activeLoadedFile));
  const showStructuredFileView = mode !== 'ai' && Boolean(activeLoadedFile) && !showFileRawEditor;
  const activeFileSizeLabel = formatFileSize(activeLoadedFile?.size);
  const hasContentToClear =
    currentInput.trim().length > 0 ||
    parsedQuestions.length > 0 ||
    Boolean(activeLoadedFile) ||
    (mode === 'ai' && (attachedImages.length > 0 || aiInstruction.trim().length > 0));

  return (
    <div className="relative">
      <div className="space-y-6">
        <PageHeader
          title="题目导入"
          subtitle="支持学习通 / PTA 网页采集（含配图）、Word / PDF / Excel 文档、图片 OCR、文本 AI 解析及 JSON / TOML 批量导入"
        />

        <SegmentedTabs
          tabs={MODE_TABS.map((tab) => ({
            ...tab,
            disabled: tab.id === 'ai' && apiChecked && !hasApiKey,
            title: tab.id === 'ai' && apiChecked && !hasApiKey ? '请先在设置中配置 API Key' : '',
          }))}
          value={mode}
          onChange={handleModeChange}
        />

        {apiChecked && !hasApiKey && (
          <AlertBanner type="warning" title="AI 智能解析暂不可用">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <span>请先在系统设置中配置 API Key；当前可直接使用 JSON 或 TOML 批量导入。</span>
              <ActionButton
                size="sm"
                variant="secondary"
                icon={Settings}
                onClick={() => openSettings('api')}
              >
                前往配置
              </ActionButton>
            </div>
          </AlertBanner>
        )}

        <div className="grid grid-cols-1 gap-6 xl:grid-cols-[minmax(0,1.15fr)_minmax(360px,0.85fr)]">
          {mode === 'web' ? (
            <WebCollectorPanel
              browserDevMode={webCollector.browserDevMode}
              status={webCollector.status}
              urlInput={webCollector.urlInput}
              onUrlInputChange={webCollector.setUrlInput}
              opening={webCollector.opening}
              extracting={webCollector.extracting}
              parsingAi={parsing}
              importing={importing}
              clearingSession={webCollector.clearingSession}
              hasApiKey={hasApiKey}
              existingDraftCount={parsedQuestions.length}
              errorMessage={webCollector.errorMessage}
              lastExtract={webCollector.lastExtract}
              clearSessionConfirmOpen={webCollector.clearSessionConfirmOpen}
              onClearSessionConfirmChange={webCollector.setClearSessionConfirmOpen}
              ptaProblemSets={webCollector.ptaProblemSets}
              loadingPtaSets={webCollector.loadingPtaSets}
              onOpenChaoxing={() => void webCollector.openChaoxing()}
              onOpenPta={() => void webCollector.openPta()}
              onLoadPtaProblemSets={() => void webCollector.loadPtaProblemSets()}
              onOpenCustomUrl={(url) => void webCollector.openCollector(url)}
              onNavigateToUrl={(url) => void webCollector.navigateToUrl(url)}
              onNavAction={(action) => void webCollector.runNavAction(action)}
              onExtractCurrent={(append) => void webCollector.extractCurrentPage({ append })}
              onParseWithAi={() => void webCollector.parseCurrentPageWithAi()}
              onStopAiParsing={handleStopParsing}
              onClearSession={() => void webCollector.clearSession()}
              onCloseCollector={() => void webCollector.closeCollector()}
            />
          ) : (
            <div ref={editorRef} className="flex flex-col gap-4">
              <input
                ref={fileInputRef}
                type="file"
                accept={currentFileAccept}
                className="hidden"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (file) void handleSelectLocalFile(file);
                }}
              />
              <input
                ref={imageInputRef}
                type="file"
                accept="image/png,image/jpeg,image/webp,image/gif,image/bmp"
                multiple
                className="hidden"
                onChange={(e) => {
                  if (e.target.files && e.target.files.length > 0) {
                    void handleAddImageFiles(e.target.files);
                  }
                }}
              />
              <JsonEditorPanel
                title={currentTitle}
                supportText={currentSupportText}
                value={currentInput}
                onChange={(e) => handleEditorChange(e.target.value)}
                onPaste={handlePasteInAiEditor}
                placeholder={currentPlaceholder}
                monospace={mode !== 'ai'}
                headerExtra={
                  <div className="flex items-center gap-2">
                    {activeLoadedFile && showFileRawEditor && (
                      <ActionButton
                        size="sm"
                        variant="secondary"
                        icon={File}
                        onClick={() => setShowFileRawEditor(false)}
                        disabled={extractingFile || parsing || importing}
                      >
                        文件视图
                      </ActionButton>
                    )}
                    {mode === 'ai' && (
                      <ActionButton
                        size="sm"
                        variant="secondary"
                        icon={ImagePlus}
                        onClick={handleOpenImagePicker}
                        disabled={extractingFile || parsing || importing}
                      >
                        上传图片
                      </ActionButton>
                    )}
                    <ActionButton
                      size="sm"
                      variant="secondary"
                      icon={FolderOpen}
                      onClick={handleOpenFilePicker}
                      disabled={extractingFile || parsing || importing}
                      loading={extractingFile}
                    >
                      {extractingFile ? '提取中...' : '选择文件'}
                    </ActionButton>
                  </div>
                }
                customBody={
                  showAiAttachmentsView ? (
                    <div className="flex h-full flex-col">
                      <div className="max-h-[210px] shrink-0 overflow-y-auto border-b border-gray-200/80 bg-gray-50/40 p-3 dark:border-[#242424] dark:bg-[#171717]">
                        <div className="flex flex-wrap items-stretch gap-2.5">
                          {activeLoadedFile && (
                            <div
                              data-testid="desktop-file-tile"
                              title={`${activeLoadedFile.name}（双击查看原文）`}
                              onDoubleClick={() => setShowFileRawEditor(true)}
                              className="group relative flex w-[108px] cursor-default flex-col items-center justify-between rounded-xl border border-gray-200/90 bg-white px-2.5 pb-2 pt-3 text-center transition-colors hover:border-gray-300 dark:border-[#2c2c2c] dark:bg-[#1d1d1d] dark:hover:border-[#3d3d3d]"
                            >
                              <button
                                type="button"
                                onClick={handleRemoveLoadedFile}
                                disabled={parsing || importing}
                                aria-label={`移除文件 ${activeLoadedFile.name}`}
                                title="移除文件"
                                className="absolute right-1 top-1 inline-flex size-5 items-center justify-center rounded-full bg-black/55 text-white opacity-80 transition-colors hover:bg-red-600 hover:opacity-100 disabled:opacity-40"
                              >
                                <X size={11} />
                              </button>
                              <DesktopFileIcon
                                fileName={activeLoadedFile.name}
                                iconUrl={loadedFileIconUrl}
                                size={36}
                              />
                              <div className="mt-1.5 w-full">
                                <p className="truncate text-[11px] font-medium text-gray-900 dark:text-gray-100">
                                  {activeLoadedFile.name}
                                </p>
                                {activeLoadedFile.summary && (
                                  <p
                                    className="mt-0.5 truncate text-[10px] text-gray-500 dark:text-gray-400"
                                    title={activeLoadedFile.summary}
                                  >
                                    {activeLoadedFile.summary}
                                  </p>
                                )}
                                <div className="mt-0.5 flex items-center justify-center gap-1.5 text-[10px] text-gray-400 dark:text-gray-500">
                                  {activeFileSizeLabel && (
                                    <span className="tabular-nums">{activeFileSizeLabel}</span>
                                  )}
                                  {inputText.trim().length > 0 && (
                                    <button
                                      type="button"
                                      onClick={() => setShowFileRawEditor(true)}
                                      className="inline-flex items-center gap-0.5 text-gray-500 underline-offset-2 hover:text-gray-900 hover:underline dark:text-gray-400 dark:hover:text-gray-100"
                                    >
                                      <Eye size={10} />
                                      原文
                                    </button>
                                  )}
                                </div>
                              </div>
                            </div>
                          )}

                          {attachedImages.map((img, idx) => {
                            const sizeLabel = formatFileSize(img.size);
                            return (
                              <div
                                key={img.id}
                                data-testid="ocr-image-thumb"
                                className="group relative flex w-[108px] flex-col overflow-hidden rounded-xl border border-gray-200/90 bg-white transition-colors hover:border-gray-300 dark:border-[#2c2c2c] dark:bg-[#1d1d1d] dark:hover:border-[#3d3d3d]"
                              >
                                <button
                                  type="button"
                                  onClick={() => setPreviewImage(img)}
                                  className="relative flex h-[68px] w-full items-center justify-center overflow-hidden bg-gray-100/80 dark:bg-[#141414]"
                                  title={`查看大图：${img.name}`}
                                >
                                  <img
                                    src={img.dataUrl}
                                    alt={img.name}
                                    className="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.04]"
                                    draggable={false}
                                  />
                                  <span className="pointer-events-none absolute inset-0 flex items-center justify-center bg-black/0 text-white opacity-0 transition-all group-hover:bg-black/25 group-hover:opacity-100">
                                    <ZoomIn size={15} />
                                  </span>
                                  <span className="absolute bottom-1 left-1 rounded bg-black/55 px-1 py-0.5 text-[9px] font-medium text-white">
                                    #{idx + 1}
                                  </span>
                                </button>
                                <button
                                  type="button"
                                  onClick={() => handleRemoveImage(img.id)}
                                  disabled={parsing || importing}
                                  aria-label={`移除图片 ${img.name}`}
                                  title="移除此图片"
                                  className="absolute right-1 top-1 inline-flex size-5 items-center justify-center rounded-full bg-black/55 text-white opacity-80 transition-colors hover:bg-red-600 hover:opacity-100 disabled:opacity-40"
                                >
                                  <X size={11} />
                                </button>
                                <div className="px-2 py-1">
                                  <p
                                    className="truncate text-[11px] font-medium text-gray-800 dark:text-gray-200"
                                    title={img.name}
                                  >
                                    {img.name}
                                  </p>
                                  {sizeLabel && (
                                    <p className="text-[10px] tabular-nums text-gray-400 dark:text-gray-500">
                                      {sizeLabel}
                                    </p>
                                  )}
                                </div>
                              </div>
                            );
                          })}

                          {attachedImages.length < 12 && (
                            <button
                              type="button"
                              onClick={handleOpenImagePicker}
                              disabled={parsing || importing}
                              className="flex min-h-[104px] w-[78px] flex-col items-center justify-center gap-1 rounded-xl border border-dashed border-gray-300 bg-transparent text-[11px] font-medium text-gray-500 transition-colors hover:border-gray-500 hover:bg-gray-100/70 hover:text-gray-800 disabled:opacity-40 dark:border-[#353535] dark:text-gray-400 dark:hover:border-gray-500 dark:hover:bg-[#222222] dark:hover:text-gray-200"
                            >
                              <Plus size={15} />
                              <span>加图片</span>
                            </button>
                          )}
                        </div>
                      </div>

                      <textarea
                        value={aiInstruction}
                        onChange={(e) => setAiInstruction(e.target.value)}
                        onPaste={handlePasteInAiEditor}
                        placeholder={
                          attachedImages.length > 0
                            ? '（可选）输入 OCR 解析要求，例如：只提取选择题、补全解析、公式转为 LaTeX，或按 Ctrl+V 继续贴图...'
                            : '（可选）输入针对该文件的解析要求，例如：只提取简答题、补充详细解析、统一公式格式，或按 Ctrl+V 贴图...'
                        }
                        className="min-h-0 flex-1 w-full resize-none overflow-y-auto border-0 bg-transparent px-4 py-3.5 text-sm leading-6 text-gray-800 placeholder:text-gray-400 focus:outline-none dark:text-gray-100 dark:placeholder:text-gray-500"
                      />
                    </div>
                  ) : showStructuredFileView && activeLoadedFile ? (
                    <div className="flex h-full flex-col">
                      <div className="shrink-0 border-b border-gray-200/80 bg-gray-50/40 p-3 dark:border-[#242424] dark:bg-[#171717]">
                        <div className="flex items-center justify-between gap-3">
                          <div
                            data-testid="desktop-file-tile"
                            title={`${activeLoadedFile.name}（双击查看原文）`}
                            onDoubleClick={() => setShowFileRawEditor(true)}
                            className="group relative flex w-[112px] cursor-default flex-col items-center rounded-xl border border-gray-200/90 bg-white px-2.5 pb-2 pt-3 text-center transition-colors hover:border-gray-300 dark:border-[#2c2c2c] dark:bg-[#1d1d1d] dark:hover:border-[#3d3d3d]"
                          >
                            <button
                              type="button"
                              onClick={() => {
                                if (parsedQuestions.length > 0) setClearConfirmOpen(true);
                                else handleClearCurrent();
                              }}
                              disabled={parsing || importing}
                              aria-label={`移除文件 ${activeLoadedFile.name}`}
                              title="移除文件"
                              className="absolute right-1 top-1 inline-flex size-5 items-center justify-center rounded-full bg-black/55 text-white opacity-80 transition-colors hover:bg-red-600 hover:opacity-100 disabled:opacity-40"
                            >
                              <X size={11} />
                            </button>
                            <DesktopFileIcon
                              fileName={activeLoadedFile.name}
                              iconUrl={loadedFileIconUrl}
                              size={36}
                            />
                            <p className="mt-1.5 w-full truncate text-[11px] font-medium text-gray-900 dark:text-gray-100">
                              {activeLoadedFile.name}
                            </p>
                            {activeFileSizeLabel && (
                              <p className="mt-0.5 text-[10px] tabular-nums text-gray-400 dark:text-gray-500">
                                {activeFileSizeLabel}
                              </p>
                            )}
                          </div>

                          <div className="flex min-w-0 flex-1 flex-col items-start gap-2 pl-1">
                            <p className="text-xs leading-5 text-gray-500 dark:text-gray-400">
                              文件已载入并自动解析，可在右侧逐题核对、编辑或导入题库；双击左侧图标或点击下方按钮可查看并修改源码。
                            </p>
                            <button
                              type="button"
                              onClick={() => setShowFileRawEditor(true)}
                              disabled={parsing || importing}
                              className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-gray-200/85 bg-white px-2.5 text-xs font-medium text-gray-600 transition-colors hover:border-gray-300 hover:bg-gray-50 hover:text-gray-900 disabled:opacity-50 dark:border-[#2e2e2e] dark:bg-[#1a1a1a] dark:text-gray-300 dark:hover:border-[#3d3d3d] dark:hover:bg-[#242424] dark:hover:text-gray-100"
                            >
                              <Eye size={13} />
                              查看原文
                            </button>
                          </div>
                        </div>
                      </div>
                      <div className="flex flex-1 items-center justify-center p-4 text-xs text-gray-400 dark:text-gray-500">
                        可继续拖入新的 {mode === 'json' ? '.json' : '.toml'} 文件替换当前文件
                      </div>
                    </div>
                  ) : undefined
                }
                className={
                  draggingOverEditor
                    ? 'ring-2 ring-gray-900/40 ring-offset-2 ring-offset-white dark:ring-gray-200/40 dark:ring-offset-[#161616]'
                    : undefined
                }
              />

              <div className="flex flex-wrap gap-3">
                {mode === 'ai' ? (
                  <>
                    <ActionButton
                      icon={attachedImages.length > 0 ? ScanText : Wand2}
                      onClick={handleParse}
                      disabled={
                        extractingFile ||
                        parsing ||
                        importing ||
                        !hasApiKey ||
                        (!inputText.trim() && attachedImages.length === 0)
                      }
                      loading={extractingFile || parsing}
                      className="min-w-48 flex-1"
                    >
                      {extractingFile
                        ? '正在提取文档内容...'
                        : parsing
                          ? streamProgress && streamProgress.totalChunks > 1
                            ? `${attachedImages.length > 0 ? 'OCR 流式识别' : 'AI 流式解析'} (${streamProgress.currentChunk}/${streamProgress.totalChunks} 段 · 已出 ${parsedQuestions.length} 题)...`
                            : parsedQuestions.length > 0
                              ? `${attachedImages.length > 0 ? 'OCR 流式识别中' : 'AI 流式解析中'} (已出 ${parsedQuestions.length} 题)...`
                              : attachedImages.length > 0
                                ? 'OCR 识别解析中...'
                                : 'AI 解析中...'
                          : attachedImages.length > 0
                            ? `OCR 识别并解析 (${attachedImages.length} 张图)`
                            : 'AI 智能解析'}
                    </ActionButton>
                    {parsing && (
                      <ActionButton
                        variant="secondary"
                        icon={Square}
                        onClick={handleStopParsing}
                        data-testid="ai-import-stop-button"
                      >
                        停止解析
                      </ActionButton>
                    )}
                  </>
                ) : mode === 'json' ? (
                  <ActionButton
                    icon={Code}
                    onClick={handleJsonParse}
                    disabled={importing || !jsonInput.trim()}
                    className="min-w-48 flex-1"
                  >
                    解析 JSON
                  </ActionButton>
                ) : (
                  <ActionButton
                    icon={Code}
                    onClick={handleTomlParse}
                    disabled={parsing || importing || !tomlInput.trim()}
                    className="min-w-48 flex-1"
                  >
                    解析 TOML
                  </ActionButton>
                )}
                <ActionButton
                  variant="secondary"
                  icon={Trash2}
                  onClick={() => {
                    if (parsedQuestions.length > 0) setClearConfirmOpen(true);
                    else handleClearCurrent();
                  }}
                  disabled={parsing || importing || !hasContentToClear}
                >
                  清空
                </ActionButton>
              </div>

              {error && (
                <AlertBanner type="danger" title={error.title}>
                  <span className="whitespace-pre-line">{error.message}</span>
                </AlertBanner>
              )}
            </div>
          )}

          <div className="flex flex-col gap-4">
            <SurfaceCard className="flex h-[460px] flex-col xl:h-[510px]" padding="p-5">
              <div className="mb-4 flex items-center justify-between gap-3">
                <h2 className="text-base font-bold text-gray-900 dark:text-white">
                  解析结果 {parsedQuestions.length > 0 && `(${parsedQuestions.length} 道题目)`}
                </h2>
                <SelectInput
                  value={selectedBankId || ''}
                  onChange={(e) => setSelectedBankId(Number(e.target.value) || null)}
                  className="h-9 min-h-9 w-44"
                  aria-label="选择目标题库"
                >
                  <option value="">选择目标题库...</option>
                  {banks.map((bank) => (
                    <option key={bank.id} value={bank.id}>
                      {bank.name}
                    </option>
                  ))}
                </SelectInput>
              </div>

              {parseWarnings && (
                <AlertBanner type="warning" className="mb-4">
                  <button
                    type="button"
                    onClick={() => setShowParseWarnings((prev) => !prev)}
                    className="flex w-full items-center justify-between gap-3 text-left"
                  >
                    <span>
                      已解析 {parseWarnings.questionCount} 道题目，有{' '}
                      {parseWarnings.chunkErrors.length}{' '}
                      {parseWarnings.source === 'toml' ? '条记录' : '个片段'}未能识别
                    </span>
                    <span className="shrink-0 text-xs font-semibold">
                      {showParseWarnings ? '收起' : '展开'}
                    </span>
                  </button>
                  {showParseWarnings && (
                    <div className="mt-3 max-h-32 space-y-2 overflow-y-auto">
                      {parseWarnings.chunkErrors.map((item, index) => {
                        const chunkIndex = getChunkIndex(item, index);
                        return (
                          <div
                            key={`${chunkIndex}-${index}`}
                            className="rounded-xl bg-white/70 px-3 py-2 text-xs dark:bg-gray-900/40"
                          >
                            <span className="font-semibold">
                              {parseWarnings.source === 'toml'
                                ? `第 ${chunkIndex + 1} 条：`
                                : `第 ${chunkIndex + 1} 个片段：`}
                            </span>
                            {item.message || '解析失败'}
                          </div>
                        );
                      })}
                    </div>
                  )}
                </AlertBanner>
              )}

              {parsing && parsedQuestions.length === 0 ? (
                <ParseResultSkeleton />
              ) : parsedQuestions.length === 0 ? (
                <ParseEmptyState />
              ) : (
                <div className="min-h-0 flex-1 space-y-3 overflow-y-auto pr-1">
                  {parsedQuestions.map((question, index) => (
                    <ParsedQuestionItem
                      key={question._uid}
                      question={question}
                      index={index}
                      typeLabel={TYPE_LABELS[question.type] || question.type}
                      errorMessage={question._importError}
                      onEdit={() => setEditingDraft(question)}
                      onRemove={() => handleRemoveQuestion(question._uid)}
                      removeIcon={Trash2}
                    />
                  ))}
                  {parsing && (
                    <div
                      data-testid="ai-import-streaming-indicator"
                      className="flex items-center justify-center gap-2 rounded-xl border border-dashed border-gray-200 bg-gray-50/70 py-3 text-xs font-medium text-gray-500 dark:border-[#2e2e2e] dark:bg-[#1a1a1a] dark:text-gray-400"
                    >
                      <Loader2 size={14} className="animate-spin" />
                      <span>正在流式识别后续题目...</span>
                    </div>
                  )}
                </div>
              )}
            </SurfaceCard>

            {parsedQuestions.length > 0 && !parsing && (
              <ActionButton
                variant="success"
                icon={Save}
                onClick={() => void handleImport()}
                disabled={importing || !selectedBankId}
                loading={importing}
                className="w-full"
              >
                {importing
                  ? '导入中...'
                  : !selectedBankId
                    ? '请先在上方选择目标题库'
                    : `导入到题库 (${parsedQuestions.length} 道)`}
              </ActionButton>
            )}
          </div>
        </div>
      </div>

      {draggingTomlFile && dragPosition && (
        <div
          className="pointer-events-none fixed z-50"
          style={{ left: dragPosition.x, top: dragPosition.y, transform: 'translate(-50%, -75%)' }}
        >
          <div
            className="flex items-center gap-2.5 rounded-xl border border-primary/30 bg-white/85 px-3.5 py-2.5 shadow-xl backdrop-blur-sm dark:bg-gray-900/85"
            style={{ opacity: 0.9 }}
          >
            {fileIconUrl ? (
              <img src={fileIconUrl} alt="" className="h-7 w-7 flex-shrink-0" draggable={false} />
            ) : (
              <File className="h-7 w-7 flex-shrink-0 text-primary/80" />
            )}
            <div className="flex flex-col">
              {draggedFileName && (
                <span className="max-w-[180px] truncate text-sm font-medium leading-tight text-gray-800 dark:text-gray-100">
                  {draggedFileName}
                </span>
              )}
              {draggingFilePaths.length > 1 && (
                <span className="text-xs text-amber-600 dark:text-amber-400">
                  {mode === 'ai'
                    ? `共 ${draggingFilePaths.length} 个文件`
                    : '仅载入第 1 个匹配文件'}
                </span>
              )}
              <span
                className={`mt-0.5 text-xs ${draggingOverEditor ? 'font-medium text-gray-900 dark:text-gray-100' : 'text-gray-400'}`}
              >
                {draggingOverEditor
                  ? mode === 'ai'
                    ? '松开即可添加到输入区'
                    : '松开即可自动解析'
                  : '拖至左侧输入区（区外松手取消）'}
              </span>
            </div>
          </div>
        </div>
      )}

      <QuestionEditDialog
        open={editingDraft !== null}
        onClose={() => setEditingDraft(null)}
        question={
          editingDraft
            ? {
                type: editingDraft.type,
                content: editingDraft.content,
                options: editingDraft.options ?? null,
                answer: editingDraft.answer,
                analysis: editingDraft.analysis ?? null,
              }
            : null
        }
        onSave={async (updated) => {
          if (!editingDraft) return;
          handleUpdateQuestion(editingDraft._uid, updated);
          setEditingDraft(null);
          toast.success('已更新待导入题目');
        }}
      />

      <Dialog
        open={previewImage !== null}
        onClose={() => setPreviewImage(null)}
        title={previewImage?.name || '图片预览'}
        size="xl"
      >
        {previewImage && (
          <div className="flex flex-col items-center gap-3">
            <img
              src={previewImage.dataUrl}
              alt={previewImage.name}
              className="max-h-[70vh] w-auto rounded-lg object-contain"
            />
          </div>
        )}
      </Dialog>

      <ConfirmDialog
        open={clearConfirmOpen}
        onClose={() => setClearConfirmOpen(false)}
        onConfirm={handleClearCurrent}
        title="清空当前内容"
        message={`确定清空当前输入以及已解析的 ${parsedQuestions.length} 道题目吗？`}
        confirmText="清空"
        type="warning"
      />
    </div>
  );
};

export default AiImport;
