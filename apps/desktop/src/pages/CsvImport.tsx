import { useState } from 'react';
import {
  Upload,
  FileDown,
  AlertCircle,
  FileText,
  X,
  ArrowLeft,
  Loader2,
  Globe,
} from 'lucide-react';
import { DuotoneCheckCircle, DuotoneUploadSimple } from '../components/MinimalIcons';
import {
  ActionButton,
  AlertBanner,
  DesktopFileIcon,
  EmptyState,
  Field,
  IconButton,
  PageHeader,
  SelectInput,
  SurfaceCard,
  ToolbarCard,
} from '../components/ui';
import { describeDocumentKind } from '../lib/documentUpload';
import { cn } from '../lib/utils';
import { useCsvImport } from '../features/csv-import/hooks/useCsvImport';
import { PtaImportDialog } from '../features/csv-import/components/PtaImportDialog';

const CsvImport = () => {
  const [ptaDialogOpen, setPtaDialogOpen] = useState(false);
  const {
    banks,
    bankId,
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
  } = useCsvImport();

  return (
    <div className="mx-auto max-w-3xl space-y-6">
      <PageHeader
        title="表格与文档批量导入"
        subtitle={
          bank
            ? `导入到题库：${bank.name}（支持 CSV / Word .docx·.doc / PDF / Excel .xlsx·.xls）`
            : '通过 CSV、Word (.docx/.doc)、PDF (.pdf) 或 Excel (.xlsx/.xls) 批量导入题目'
        }
        actions={
          <div className="flex flex-wrap gap-2.5">
            <ActionButton
              variant="secondary"
              icon={Globe}
              onClick={() => setPtaDialogOpen(true)}
              disabled={uploadStatus === 'importing'}
            >
              从 PTA 导入
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={FileText}
              onClick={() => void handleSelectDocumentFile()}
              disabled={uploadStatus === 'importing'}
            >
              导入 Word / PDF / Excel
            </ActionButton>
            <ActionButton
              variant="secondary"
              icon={FileDown}
              onClick={() => void handleDownloadTemplate()}
              disabled={downloading}
              loading={downloading}
            >
              {downloading ? '下载中...' : '下载模板'}
            </ActionButton>
            <ActionButton variant="secondary" icon={ArrowLeft} onClick={handleBackToBank}>
              返回题库
            </ActionButton>
          </div>
        }
      />

      <ToolbarCard>
        <Field label="目标题库" required hint="选择题目将要导入的目标题库">
          <SelectInput
            value={selectedBankId || ''}
            onChange={(e) => setSelectedBankId(e.target.value ? Number(e.target.value) : null)}
            disabled={uploadStatus === 'importing'}
          >
            <option value="">请选择题库...</option>
            {banks.map((item) => (
              <option key={item.id} value={item.id}>
                {item.name}
              </option>
            ))}
          </SelectInput>
        </Field>
      </ToolbarCard>

      {errorMessage && uploadStatus !== 'error' && (
        <AlertBanner type="danger" title="操作失败" className="items-center">
          <div className="flex items-center justify-between gap-3">
            <span>{errorMessage}</span>
            <button
              type="button"
              onClick={() => setErrorMessage('')}
              className="rounded-lg p-1 text-danger transition-colors hover:bg-red-100 dark:hover:bg-red-900/30"
              aria-label="关闭错误提示"
              title="关闭错误提示"
            >
              <X size={16} />
            </button>
          </div>
        </AlertBanner>
      )}

      <SurfaceCard padding="p-6 sm:p-8">
        {!file ? (
          <button
            type="button"
            onClick={() => void handleSelectFile()}
            className={cn(
              'group flex min-h-[240px] w-full flex-col items-center justify-center rounded-card border border-dashed p-8 text-center transition-colors',
              draggingCsv
                ? 'border-gray-900 bg-gray-100 dark:border-gray-200 dark:bg-[#242424]'
                : 'border-gray-300 bg-white hover:border-gray-900 hover:bg-gray-50/80 dark:border-[#363636] dark:bg-[#161616] dark:hover:border-gray-400 dark:hover:bg-[#202020]',
            )}
          >
            <DuotoneUploadSimple
              size={30}
              className="mb-3 text-gray-500 transition-colors group-hover:text-gray-800 dark:text-gray-400 dark:group-hover:text-gray-200"
            />
            <h3 className="text-base font-semibold text-gray-900 dark:text-gray-100">
              {draggingCsv
                ? '松开即可载入题目文件'
                : '点击选择 CSV 文件，或点击右上角导入 Word / PDF / Excel'}
            </h3>
            <p className="mt-1 text-sm text-gray-500 dark:text-gray-400">
              支持直接拖拽 .csv / .docx（含公式与表格）/ .doc / .pdf / .xlsx / .xls 文件到窗口
            </p>
          </button>
        ) : (
          <div className="space-y-5">
            <div className="flex items-center gap-4 rounded-2xl border border-green-100 bg-green-50/60 p-4 dark:border-green-900/30 dark:bg-green-900/15">
              <DesktopFileIcon fileName={file.name} iconUrl={fileIconUrl} size={40} />
              <div className="min-w-0 flex-1">
                <p className="truncate font-bold text-gray-900 dark:text-gray-100">{file.name}</p>
                <p className="text-sm text-gray-500 dark:text-gray-400">已选择文件</p>
              </div>
              {(uploadStatus === 'idle' || uploadStatus === 'parsed') && (
                <IconButton
                  label="移除文件"
                  icon={X}
                  tooltip={false}
                  onClick={handleReset}
                  className="text-gray-500 hover:bg-red-50 hover:text-danger dark:hover:bg-red-900/20"
                />
              )}
            </div>

            {uploadStatus === 'idle' && (
              <ActionButton
                onClick={() => void handleParseFile()}
                className="w-full"
                icon={FileText}
                size="lg"
              >
                解析文件
              </ActionButton>
            )}

            {uploadStatus === 'parsing' && (
              <div className="flex flex-col items-center justify-center gap-3 py-8 text-gray-500 dark:text-gray-400">
                <Loader2 className="size-8 animate-spin text-primary" />
                <p className="text-sm font-medium">
                  正在解析 {describeDocumentKind(file.name)} 数据...
                </p>
              </div>
            )}

            {uploadStatus === 'parsed' && parseResult && (
              <div className="space-y-4">
                <div className="grid grid-cols-3 gap-4">
                  <div className="rounded-2xl bg-gray-50 p-4 text-center dark:bg-gray-800/80">
                    <p className="text-3xl font-extrabold text-gray-900 dark:text-gray-100">
                      {parseResult.totalRows}
                    </p>
                    <p className="text-sm text-gray-500 dark:text-gray-400">总行数</p>
                  </div>
                  <div className="rounded-2xl bg-green-50 p-4 text-center dark:bg-green-900/20">
                    <p className="text-3xl font-extrabold text-green-600 dark:text-green-400">
                      {parseResult.valid.length}
                    </p>
                    <p className="text-sm text-gray-500 dark:text-gray-400">有效题目</p>
                  </div>
                  <div className="rounded-2xl bg-red-50 p-4 text-center dark:bg-red-900/20">
                    <p className="text-3xl font-extrabold text-red-600 dark:text-red-400">
                      {parseResult.errors.length}
                    </p>
                    <p className="text-sm text-gray-500 dark:text-gray-400">错误行</p>
                  </div>
                </div>

                {parseResult.errors.length > 0 && (
                  <div className="max-h-48 overflow-y-auto rounded-2xl border border-red-100 bg-red-50 p-4 dark:border-red-900/40 dark:bg-red-900/20">
                    <h4 className="mb-2 flex items-center gap-2 font-bold text-red-700 dark:text-red-400">
                      <AlertCircle size={16} />
                      解析错误详情
                    </h4>
                    <ul className="space-y-1 text-sm text-red-600 dark:text-red-300">
                      {parseResult.errors.map((err, idx) => (
                        <li key={idx}>
                          第 {err.row} 行{err.field ? `，${err.field}` : ''}：{err.message}
                        </li>
                      ))}
                    </ul>
                  </div>
                )}

                {parseResult.valid.length > 0 ? (
                  <ActionButton
                    onClick={() => void handleImport()}
                    disabled={!bankId}
                    className="w-full"
                    size="lg"
                    icon={Upload}
                  >
                    {bankId ? `导入 ${parseResult.valid.length} 道题目` : '请先在上方选择目标题库'}
                  </ActionButton>
                ) : (
                  <EmptyState
                    icon={FileText}
                    title="没有可导入的有效题目"
                    description="请检查 CSV 文件格式、题型和答案字段。"
                    action={
                      <ActionButton variant="secondary" onClick={handleReset}>
                        重新选择文件
                      </ActionButton>
                    }
                    className="min-h-[180px] bg-gray-50/70 dark:bg-gray-800/30"
                  />
                )}
              </div>
            )}

            {uploadStatus === 'importing' && (
              <div className="flex flex-col items-center justify-center gap-3 py-8 text-gray-500 dark:text-gray-400">
                <Loader2 className="size-8 animate-spin text-primary" />
                <p className="text-sm font-medium">正在写入题库，请稍候...</p>
              </div>
            )}

            {uploadStatus === 'success' && importResult && (
              <div className="space-y-4">
                <EmptyState
                  icon={DuotoneCheckCircle}
                  title="导入完成"
                  description={
                    <>
                      成功导入 {importResult.success} 道题目
                      {importResult.failed > 0 && (
                        <span className="text-red-500">，{importResult.failed} 道失败</span>
                      )}
                    </>
                  }
                  action={
                    <div className="flex gap-3">
                      <ActionButton variant="secondary" onClick={handleReset}>
                        继续导入
                      </ActionButton>
                      <ActionButton onClick={handleBackToBank}>返回题库</ActionButton>
                    </div>
                  }
                  className="bg-green-50/60 dark:bg-green-900/15"
                />

                {importResult.errors && importResult.errors.length > 0 && (
                  <div className="max-h-48 overflow-y-auto rounded-2xl border border-amber-200 bg-amber-50 p-4 dark:border-amber-900/40 dark:bg-amber-950/30">
                    <h4 className="mb-2 text-sm font-bold text-amber-800 dark:text-amber-300">
                      失败行明细
                    </h4>
                    <ul className="space-y-1 text-xs text-amber-700 dark:text-amber-200">
                      {importResult.errors.map((err, idx) => (
                        <li key={idx}>
                          第 {(err.row ?? err.index ?? idx) + (err.row ? 0 : 1)} 条：
                          {err.message}
                        </li>
                      ))}
                    </ul>
                  </div>
                )}
              </div>
            )}

            {uploadStatus === 'error' && (
              <EmptyState
                icon={AlertCircle}
                title="操作失败"
                description={errorMessage || '未知错误'}
                action={
                  <ActionButton variant="secondary" onClick={handleReset}>
                    重新选择文件
                  </ActionButton>
                }
                className="bg-red-50/60 dark:bg-red-900/15"
              />
            )}
          </div>
        )}
      </SurfaceCard>

      <PtaImportDialog
        open={ptaDialogOpen}
        onClose={() => setPtaDialogOpen(false)}
        banks={banks}
        selectedBankId={selectedBankId}
        onSelectBankId={setSelectedBankId}
      />
    </div>
  );
};

export default CsvImport;
