import { useState } from 'react';
import { Code2, Download, Eye, FileText, Layers, Printer } from 'lucide-react';
import { toast } from 'sonner';
import {
  exportAnkiApkg,
  exportTypesetBank,
  previewTypesetBank,
  type TypesetAnswerMode,
  type TypesetExportFormat,
  type TypesetPreview,
  type TypesetTemplate,
} from '../../../api';
import Dialog from '../../../components/Dialog';
import { ActionButton, Field, SelectInput, TextInput } from '../../../components/ui';

type ExamExportDialogProps = {
  open: boolean;
  onClose: () => void;
  bankId: number;
  bankName: string;
  selectedQuestionIds: number[];
};

export function ExamExportDialog({
  open,
  onClose,
  bankId,
  bankName,
  selectedQuestionIds,
}: ExamExportDialogProps) {
  const [title, setTitle] = useState(bankName);
  const [subtitle, setSubtitle] = useState('');
  const [template, setTemplate] = useState<TypesetTemplate>('a4Standard');
  const [answerMode, setAnswerMode] = useState<TypesetAnswerMode>('withAnswers');
  const [showSealingLine, setShowSealingLine] = useState(true);
  const [useSelectedOnly, setUseSelectedOnly] = useState(false);
  const [busyFormat, setBusyFormat] = useState<string | null>(null);
  const [preview, setPreview] = useState<TypesetPreview | null>(null);
  const [previewTab, setPreviewTab] = useState<'html' | 'typst'>('html');

  const buildOptions = (format: TypesetExportFormat | null) => ({
    bankId,
    title: title.trim() || bankName,
    subtitle: subtitle.trim() || null,
    template,
    answerMode,
    showSealingLine,
    format,
    questionIds: useSelectedOnly && selectedQuestionIds.length > 0 ? selectedQuestionIds : null,
  });

  const handlePreview = async () => {
    setBusyFormat('preview');
    try {
      const res = await previewTypesetBank(buildOptions(null));
      setPreview(res);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : '生成排版预览失败');
    } finally {
      setBusyFormat(null);
    }
  };

  const handleExport = async (format: TypesetExportFormat) => {
    setBusyFormat(format);
    try {
      const res = await exportTypesetBank(buildOptions(format));
      if (res.success) {
        toast.success(`已导出 ${res.count ?? ''} 道题目到 ${res.filePath ?? '目标文件'}`);
      }
    } catch (err) {
      toast.error(err instanceof Error ? err.message : '导出试卷失败');
    } finally {
      setBusyFormat(null);
    }
  };

  const handleExportAnki = async () => {
    setBusyFormat('apkg');
    try {
      const res = await exportAnkiApkg(bankId);
      if (res.success) {
        toast.success(`已导出 Anki 牌组（${res.count ?? 0} 张卡片）`);
      }
    } catch (err) {
      toast.error(err instanceof Error ? err.message : '导出 Anki .apkg 失败');
    } finally {
      setBusyFormat(null);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} title="离线组卷排版与 Anki 导出" size="lg">
      <div className="space-y-5">
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <Field label="试卷主标题">
            <TextInput
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder={bankName}
            />
          </Field>
          <Field label="副标题 / 考试说明（可选）">
            <TextInput
              value={subtitle}
              onChange={(e) => setSubtitle(e.target.value)}
              placeholder="例如：闭卷 120 分钟 · 满分 100 分"
            />
          </Field>
        </div>

        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <Field label="纸张与版式模板">
            <SelectInput
              value={template}
              onChange={(e) => setTemplate(e.target.value as TypesetTemplate)}
            >
              <option value="a4Standard">A4 标准单栏试卷</option>
              <option value="b4TwoColumn">B4 横向双栏正式考试卷</option>
              <option value="wrongBookSheet">A4 错题巩固复盘纸（带订正区）</option>
            </SelectInput>
          </Field>

          <Field label="答案与解析排版模式">
            <SelectInput
              value={answerMode}
              onChange={(e) => setAnswerMode(e.target.value as TypesetAnswerMode)}
            >
              <option value="questionsOnly">纯题目卷（不含答案）</option>
              <option value="withAnswers">卷尾独立附参考答案与解析</option>
              <option value="inlineRedAnalysis">题下红色参考答案与解析版</option>
            </SelectInput>
          </Field>
        </div>

        <div className="flex flex-wrap items-center gap-5 text-xs text-gray-700 dark:text-gray-300">
          <label className="inline-flex cursor-pointer items-center gap-2">
            <input
              type="checkbox"
              checked={showSealingLine}
              onChange={(e) => setShowSealingLine(e.target.checked)}
              className="rounded border-gray-300"
            />
            显示左侧密封装订线与考生信息栏
          </label>

          {selectedQuestionIds.length > 0 && (
            <label className="inline-flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                checked={useSelectedOnly}
                onChange={(e) => setUseSelectedOnly(e.target.checked)}
                className="rounded border-gray-300"
              />
              仅排版当前勾选的 {selectedQuestionIds.length} 道题目
            </label>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2 border-t border-gray-200/80 pt-4 dark:border-[#292929]">
          <ActionButton
            icon={Download}
            loading={busyFormat === 'pdf'}
            disabled={busyFormat !== null}
            onClick={() => void handleExport('pdf')}
          >
            导出离线 PDF
          </ActionButton>
          <ActionButton
            variant="secondary"
            icon={Printer}
            loading={busyFormat === 'html'}
            disabled={busyFormat !== null}
            onClick={() => void handleExport('html')}
          >
            导出打印 HTML
          </ActionButton>
          <ActionButton
            variant="secondary"
            icon={Code2}
            loading={busyFormat === 'typst'}
            disabled={busyFormat !== null}
            onClick={() => void handleExport('typst')}
          >
            导出 Typst (.typ)
          </ActionButton>
          <ActionButton
            variant="secondary"
            icon={Layers}
            loading={busyFormat === 'apkg'}
            disabled={busyFormat !== null}
            onClick={() => void handleExportAnki()}
          >
            导出 Anki (.apkg)
          </ActionButton>
          <ActionButton
            variant="secondary"
            icon={Eye}
            loading={busyFormat === 'preview'}
            disabled={busyFormat !== null}
            onClick={() => void handlePreview()}
          >
            实时预览
          </ActionButton>
        </div>

        {preview && (
          <div className="space-y-2 rounded-xl border border-gray-200/80 bg-gray-50/70 p-3 dark:border-[#292929] dark:bg-[#121212]">
            <div className="flex items-center justify-between">
              <span className="flex items-center gap-1.5 text-xs font-semibold text-gray-700 dark:text-gray-300">
                <FileText className="size-3.5" />
                排版预览（共 {preview.questionCount} 题）
              </span>
              <div className="flex gap-1">
                <button
                  type="button"
                  onClick={() => setPreviewTab('html')}
                  className={`rounded-md px-2.5 py-1 text-xs font-medium ${
                    previewTab === 'html'
                      ? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
                      : 'text-gray-600 hover:bg-gray-200 dark:text-gray-400 dark:hover:bg-[#242424]'
                  }`}
                >
                  版式预览
                </button>
                <button
                  type="button"
                  onClick={() => setPreviewTab('typst')}
                  className={`rounded-md px-2.5 py-1 text-xs font-medium ${
                    previewTab === 'typst'
                      ? 'bg-gray-900 text-white dark:bg-gray-100 dark:text-gray-900'
                      : 'text-gray-600 hover:bg-gray-200 dark:text-gray-400 dark:hover:bg-[#242424]'
                  }`}
                >
                  Typst 源码
                </button>
              </div>
            </div>

            {previewTab === 'html' ? (
              <iframe
                title="试卷排版预览"
                sandbox=""
                srcDoc={preview.htmlDocument}
                className="h-72 w-full rounded-lg border border-gray-200 bg-white dark:border-[#2a2a2a]"
              />
            ) : (
              <pre className="max-h-72 overflow-auto rounded-lg border border-gray-200 bg-white p-3 font-mono text-[11px] leading-relaxed text-gray-800 dark:border-[#2a2a2a] dark:bg-[#161616] dark:text-gray-200">
                {preview.typstSource}
              </pre>
            )}
          </div>
        )}
      </div>
    </Dialog>
  );
}

export default ExamExportDialog;
