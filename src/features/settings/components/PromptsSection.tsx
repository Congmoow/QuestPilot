import { useState } from 'react';
import { ChevronDown, ChevronUp, Loader2, Pencil, Plus, Trash2 } from 'lucide-react';
import { DuotoneChatText } from '../../../components/MinimalIcons';
import ConfirmDialog from '../../../components/ConfirmDialog';
import { Dialog } from '../../../components/Dialog';
import {
  ActionButton,
  AlertBanner,
  Field,
  IconButton,
  SurfaceCard,
  TextareaInput,
  TextInput,
} from '../../../components/ui';
import { cn } from '../../../lib/utils';
import { usePrompts } from '../hooks/usePrompts';

const PromptsSection = ({ embedded = false }: { embedded?: boolean }) => {
  const [expandedIds, setExpandedIds] = useState<Set<number>>(() => new Set());
  const {
    prompts,
    isLoading,
    isError,
    refetch,
    editingPrompt,
    promptName,
    setPromptName,
    promptContent,
    setPromptContent,
    showPromptForm,
    savingPrompt,
    deletePromptDialogOpen,
    deletingPrompt,
    deletingPromptLoading,
    resetPromptForm,
    handleSavePrompt,
    handleEditPrompt,
    handleOpenDeletePromptDialog,
    handleCloseDeletePromptDialog,
    handleDeletePrompt,
    setShowPromptForm,
  } = usePrompts();

  const toggleExpand = (id: number) => {
    setExpandedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  };

  const body = (
    <>
      {embedded ? (
        <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
          <p className="min-w-0 flex-1 text-xs leading-5 text-gray-500 dark:text-gray-400">
            自定义 AI 问答的系统提示词，可以让 AI 扮演不同角色或专注于特定领域。
          </p>
          <ActionButton
            size="sm"
            icon={Plus}
            onClick={() => {
              resetPromptForm();
              setShowPromptForm(true);
            }}
          >
            新建 Prompt
          </ActionButton>
        </div>
      ) : (
        <div className="mb-4 flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
          <div className="flex items-start gap-3">
            <DuotoneChatText
              size={22}
              className="mt-0.5 shrink-0 text-gray-600 dark:text-gray-400"
            />
            <div>
              <h2 className="text-base font-bold text-gray-900 dark:text-white">AI Prompt 管理</h2>
              <p className="mt-1 max-w-3xl text-xs leading-5 text-gray-500 dark:text-gray-400">
                自定义 AI 问答的系统提示词，可以让 AI 扮演不同角色或专注于特定领域。
              </p>
            </div>
          </div>
          <ActionButton
            icon={Plus}
            onClick={() => {
              resetPromptForm();
              setShowPromptForm(true);
            }}
          >
            新建 Prompt
          </ActionButton>
        </div>
      )}

      <Dialog
        open={showPromptForm}
        onClose={resetPromptForm}
        title={editingPrompt ? '编辑 Prompt' : '新建 Prompt'}
        size="lg"
      >
        <div className="space-y-4">
          <Field label="名称" required>
            <TextInput
              autoFocus
              value={promptName}
              onChange={(e) => setPromptName(e.target.value)}
              placeholder="如：英语老师、数学助手"
            />
          </Field>
          <Field label="提示词内容" required>
            <TextareaInput
              value={promptContent}
              onChange={(e) => setPromptContent(e.target.value)}
              placeholder="描述 AI 的角色、能力和回答风格..."
              rows={8}
            />
          </Field>
          <div className="flex flex-wrap justify-end gap-3 pt-2">
            <ActionButton variant="secondary" onClick={resetPromptForm} disabled={savingPrompt}>
              取消
            </ActionButton>
            <ActionButton
              onClick={handleSavePrompt}
              disabled={savingPrompt || !promptName.trim() || !promptContent.trim()}
              loading={savingPrompt}
            >
              保存
            </ActionButton>
          </div>
        </div>
      </Dialog>

      {isLoading ? (
        <div className="flex items-center gap-2 py-6 text-sm text-gray-400">
          <Loader2 size={16} className="animate-spin" />
          正在加载 Prompt 列表...
        </div>
      ) : isError ? (
        <AlertBanner type="danger" title="加载 Prompt 失败">
          <div className="flex items-center justify-between gap-3">
            <span>无法读取自定义提示词列表。</span>
            <ActionButton size="sm" variant="secondary" onClick={() => refetch()}>
              重试
            </ActionButton>
          </div>
        </AlertBanner>
      ) : prompts.length === 0 ? (
        <p className="py-4 text-center text-sm text-gray-400 dark:text-gray-500">
          暂无 Prompt，点击右上角「新建 Prompt」开始创建。
        </p>
      ) : (
        <div className="grid gap-3">
          {prompts.map((prompt) => {
            const expanded = expandedIds.has(prompt.id);
            const isLong = prompt.content.length > 100 || prompt.content.includes('\n');
            return (
              <div
                key={prompt.id}
                className="rounded-xl border border-gray-200/85 bg-white p-4 dark:border-[#292929] dark:bg-[#161616]"
              >
                <div className="flex items-start justify-between gap-4">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <h4 className="text-sm font-bold text-gray-900 dark:text-white">
                        {prompt.name}
                      </h4>
                      {prompt.isDefault && (
                        <span className="rounded-chip border border-gray-200 bg-gray-100 px-2 py-0.5 text-xs font-medium text-gray-700 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300">
                          默认
                        </span>
                      )}
                    </div>
                    <p
                      className={cn(
                        'mt-1 whitespace-pre-wrap text-xs leading-5 text-gray-500 dark:text-gray-400',
                        !expanded && 'line-clamp-2',
                      )}
                    >
                      {prompt.content}
                    </p>
                    {isLong && (
                      <button
                        type="button"
                        onClick={() => toggleExpand(prompt.id)}
                        className="mt-1.5 inline-flex items-center gap-0.5 text-xs font-medium text-gray-600 hover:text-gray-900 hover:underline dark:text-gray-400 dark:hover:text-gray-100"
                      >
                        {expanded ? (
                          <>
                            收起 <ChevronUp size={13} />
                          </>
                        ) : (
                          <>
                            展开全文 <ChevronDown size={13} />
                          </>
                        )}
                      </button>
                    )}
                  </div>
                  <div className="flex items-center gap-2">
                    <IconButton
                      label="编辑 Prompt"
                      icon={Pencil}
                      onClick={() => handleEditPrompt(prompt)}
                    />
                    {!prompt.isDefault && (
                      <IconButton
                        label="删除 Prompt"
                        icon={Trash2}
                        onClick={() => handleOpenDeletePromptDialog(prompt)}
                        className="hover:bg-red-50 hover:text-danger dark:hover:bg-red-900/20"
                      />
                    )}
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}

      <ConfirmDialog
        open={deletePromptDialogOpen}
        onClose={handleCloseDeletePromptDialog}
        onConfirm={handleDeletePrompt}
        title="删除 Prompt"
        message={`确定要删除 Prompt「${deletingPrompt?.name || ''}」吗？删除后将无法恢复。`}
        confirmText="删除"
        type="danger"
        loading={deletingPromptLoading}
      />
    </>
  );

  return embedded ? <div>{body}</div> : <SurfaceCard padding="p-6">{body}</SurfaceCard>;
};

export default PromptsSection;
