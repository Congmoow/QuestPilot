import { useContext, useEffect, useRef, useState, type ElementType } from 'react';
import { useNavigate } from '@tanstack/react-router';
import { Code, File, FolderOpen, Save, Settings, Trash2, Wand2 } from 'lucide-react';
import { toast } from 'sonner';
import ConfirmDialog from '../components/ConfirmDialog';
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
  JsonEditorPanel,
  PageHeader,
  ParsedQuestionItem,
  ParseEmptyState,
  ParseResultSkeleton,
  SelectInput,
  SegmentedTabs,
  SurfaceCard,
} from '../components/ui';
import { TYPE_LABELS } from '../lib/questionLabels';
import {
  useAiImport,
  type ImportMode,
  type ParsedQuestionDraft,
} from '../features/ai-import/hooks/useAiImport';
import { getChunkIndex } from '../features/ai-import/utils/normalize';

const MODE_TABS: Array<{ id: ImportMode; label: string; icon: ElementType }> = [
  { id: 'ai', label: 'AI 智能解析', icon: DuotoneMagicWand },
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

const AiImport = () => {
  const navigate = useNavigate();
  const { openSettings } = useContext(ThemeContext);
  const editorRef = useRef<HTMLDivElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [editingDraft, setEditingDraft] = useState<ParsedQuestionDraft | null>(null);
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
    draggingTomlFile,
    draggingOverEditor,
    draggingFilePaths,
    dragPosition,
    fileIconUrl,
    parsing,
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
    handleRemoveQuestion,
    handleUpdateQuestion,
    handleImport,
    handleClearCurrent,
    handleJsonParse,
    handleTomlParse,
    handleSelectLocalFile,
    handleModeChange,
  } = useAiImport(editorRef);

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
        : '拖拽 .md / .txt 文件到左侧编辑区自动解析，也可点击选择文件或直接粘贴';
  const currentFileAccept =
    mode === 'toml' ? '.toml' : mode === 'json' ? '.json,application/json' : '.md,.markdown,.txt';

  const handleOpenFilePicker = () => {
    if (!fileInputRef.current) return;
    fileInputRef.current.value = '';
    fileInputRef.current.click();
  };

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

  const hasContentToClear = currentInput.trim().length > 0 || parsedQuestions.length > 0;

  return (
    <div className="relative">
      <div className="space-y-6">
        <PageHeader title="题目导入" subtitle="支持 AI 解析、JSON 与 TOML 批量导入" />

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
            <JsonEditorPanel
              title={currentTitle}
              supportText={currentSupportText}
              value={currentInput}
              onChange={(e) => handleEditorChange(e.target.value)}
              placeholder={currentPlaceholder}
              monospace={mode !== 'ai'}
              headerExtra={
                <ActionButton
                  size="sm"
                  variant="secondary"
                  icon={FolderOpen}
                  onClick={handleOpenFilePicker}
                  disabled={parsing || importing}
                >
                  选择文件
                </ActionButton>
              }
              className={
                draggingOverEditor
                  ? 'ring-2 ring-gray-900/40 ring-offset-2 ring-offset-white dark:ring-gray-200/40 dark:ring-offset-[#161616]'
                  : undefined
              }
            />

            <div className="flex flex-wrap gap-3">
              {mode === 'ai' ? (
                <ActionButton
                  icon={Wand2}
                  onClick={handleParse}
                  disabled={parsing || importing || !hasApiKey || !inputText.trim()}
                  loading={parsing}
                  className="min-w-48 flex-1"
                >
                  {parsing ? 'AI 解析中...' : 'AI 智能解析'}
                </ActionButton>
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

            {loadedFile?.mode === mode && (
              <AlertBanner type="info" title="已从文件加载">
                <span className="break-all">{loadedFile.name}</span>
              </AlertBanner>
            )}

            {error && (
              <AlertBanner type="danger" title={error.title}>
                <span className="whitespace-pre-line">{error.message}</span>
              </AlertBanner>
            )}
          </div>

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

              {parsing ? (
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
                </div>
              )}
            </SurfaceCard>

            {parsedQuestions.length > 0 && (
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
                  仅载入第 1 个匹配文件
                </span>
              )}
              <span
                className={`mt-0.5 text-xs ${draggingOverEditor ? 'font-medium text-gray-900 dark:text-gray-100' : 'text-gray-400'}`}
              >
                {draggingOverEditor ? '松开即可自动解析' : '拖至左侧输入区（区外松手取消）'}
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
