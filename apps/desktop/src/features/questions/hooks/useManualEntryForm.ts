import { useEffect, useMemo, useState, type SetStateAction } from 'react';
import { useForm, useStore } from '@tanstack/react-form';
import { useNavigate, useSearch } from '@tanstack/react-router';
import { toast } from 'sonner';
import { clearDraft, loadDraft, saveDraft } from '../../../api';
import type { DraftData, QuestionOption, QuestionType } from '../../../api';
import { useQuestionBanks } from '../../../entities/banks/useBanks';
import { useQuestionMutations } from '../../../entities/questions/useQuestions';
import { countFillBlanks } from '../../../lib/fillBlank';
import { syncBankKnowledgeInBackground } from '../../../entities/knowledge/autoClassify';
import {
  buildManualEntrySubmitPayload,
  validateManualEntry,
  type ManualEntryFormValues,
} from '../schemas/manualEntrySchema';

export type ManualEntryFormData = {
  content: string;
  options: QuestionOption[];
  answer: string;
  answers: string[];
  fillAnswers: string[];
  analysis: string;
};

export type QuestionTypeTab = { id: QuestionType; label: string };

const initialOptions = (): QuestionOption[] => [
  { id: 'A', text: '' },
  { id: 'B', text: '' },
  { id: 'C', text: '' },
  { id: 'D', text: '' },
];

export const initialFormData = (): ManualEntryFormData => ({
  content: '',
  options: initialOptions(),
  answer: '',
  answers: [],
  fillAnswers: [],
  analysis: '',
});

const initialFormValues = (): ManualEntryFormValues => ({
  type: 'single',
  ...initialFormData(),
});

export const questionTypes: QuestionTypeTab[] = [
  { id: 'single', label: '单选题' },
  { id: 'multiple', label: '多选题' },
  { id: 'boolean', label: '判断题' },
  { id: 'fill', label: '填空题' },
  { id: 'short', label: '简答题' },
];

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

const syncFillLength = (fillAnswers: string[], blankCount: number): string[] => {
  const next = fillAnswers.slice(0, blankCount);
  while (next.length < blankCount) next.push('');
  return next;
};

export const useManualEntryForm = () => {
  const navigate = useNavigate();
  const { bankId: bankIdFromUrl } = useSearch({ from: '/manual-entry' });
  const { banks } = useQuestionBanks();
  const [manualBankId, setManualBankId] = useState<number | null>(null);
  const selectedBankId = manualBankId ?? bankIdFromUrl ?? (banks.length === 1 ? banks[0].id : null);
  const setSelectedBankId = (id: number | null) => setManualBankId(id);
  const { addQuestion } = useQuestionMutations(selectedBankId);

  const [errors, setErrors] = useState<string[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const [savingDraft, setSavingDraft] = useState(false);
  const [draftLoaded, setDraftLoaded] = useState(false);
  const [leaveConfirmOpen, setLeaveConfirmOpen] = useState(false);

  const form = useForm({
    defaultValues: initialFormValues(),
  });

  const values = useStore(form.store, (state) => state.values);
  const activeTab = values.type;
  const blankCount = useMemo(() => countFillBlanks(values.content), [values.content]);

  const formData: ManualEntryFormData = useMemo(
    () => ({
      content: values.content,
      options: values.options,
      answer: values.answer,
      answers: values.answers,
      fillAnswers:
        activeTab === 'fill' ? syncFillLength(values.fillAnswers, blankCount) : values.fillAnswers,
      analysis: values.analysis,
    }),
    [values, activeTab, blankCount],
  );

  const setFormData = (updater: SetStateAction<ManualEntryFormData>) => {
    const current = form.state.values;
    const prevSlice: ManualEntryFormData = {
      content: current.content,
      options: current.options,
      answer: current.answer,
      answers: current.answers,
      fillAnswers: current.fillAnswers,
      analysis: current.analysis,
    };
    const nextSlice = typeof updater === 'function' ? updater(prevSlice) : updater;
    form.setFieldValue('content', nextSlice.content);
    form.setFieldValue('options', nextSlice.options);
    form.setFieldValue('answer', nextSlice.answer);
    form.setFieldValue('answers', nextSlice.answers);
    form.setFieldValue('fillAnswers', nextSlice.fillAnswers);
    form.setFieldValue('analysis', nextSlice.analysis);
  };

  useEffect(() => {
    let active = true;
    const restoreDraft = async () => {
      try {
        const draft = await loadDraft();
        if (active && draft) {
          form.reset({
            type: draft.type || 'single',
            content: draft.content || '',
            options: draft.options && draft.options.length >= 2 ? draft.options : initialOptions(),
            answer: draft.answer || '',
            answers: draft.answers || [],
            fillAnswers: draft.fillAnswers || [],
            analysis: draft.analysis || '',
          });
          setDraftLoaded(true);
        }
      } catch (err) {
        console.error('恢复草稿失败:', err);
      }
    };
    void restoreDraft();
    return () => {
      active = false;
    };
  }, [form]);

  const isDirty = useMemo(() => {
    const hasContent = formData.content.trim() !== '';
    const hasOptions = formData.options.some((opt) => opt.text.trim() !== '');
    const hasAnswer =
      formData.answer.trim() !== '' ||
      formData.answers.length > 0 ||
      formData.fillAnswers.some((a) => a.trim() !== '');
    const hasAnalysis = formData.analysis.trim() !== '';
    return hasContent || hasOptions || hasAnswer || hasAnalysis;
  }, [formData]);

  const handleTabChange = (nextTab: QuestionType) => {
    const prev = form.state.values;
    const prevTab = prev.type;
    setErrors([]);
    form.setFieldValue('type', nextTab);
    if (prevTab === 'single' && nextTab === 'multiple') {
      form.setFieldValue('answers', prev.answer ? [prev.answer] : []);
      form.setFieldValue('answer', '');
      form.setFieldValue('fillAnswers', []);
    } else if (prevTab === 'multiple' && nextTab === 'single') {
      form.setFieldValue('answer', prev.answers[0] || '');
      form.setFieldValue('answers', []);
      form.setFieldValue('fillAnswers', []);
    } else {
      form.setFieldValue('answer', '');
      form.setFieldValue('answers', []);
      form.setFieldValue(
        'fillAnswers',
        nextTab === 'fill' ? syncFillLength(prev.fillAnswers, countFillBlanks(prev.content)) : [],
      );
    }
  };

  const addOption = () => {
    const options = form.state.values.options;
    if (options.length >= 8) return;
    const nextId = String.fromCharCode(65 + options.length);
    form.setFieldValue('options', [...options, { id: nextId, text: '' }]);
  };

  const removeOption = (index: number) => {
    const prev = form.state.values;
    if (prev.options.length <= 2) return;
    const removedId = prev.options[index].id;
    const newOptions = prev.options.filter((_, i) => i !== index);
    const reindexed = newOptions.map((opt, i) => ({ ...opt, id: String.fromCharCode(65 + i) }));

    let newAnswer = prev.answer;
    let newAnswers = prev.answers;

    if (prev.type === 'single') {
      if (prev.answer === removedId) {
        newAnswer = '';
      } else if (prev.answer) {
        const answerIdx = prev.options.findIndex((o) => o.id === prev.answer);
        if (answerIdx > index) {
          newAnswer = String.fromCharCode(65 + answerIdx - 1);
        }
      }
    }
    if (prev.type === 'multiple') {
      newAnswers = prev.answers
        .filter((a) => a !== removedId)
        .map((a) => {
          const oldIndex = a.charCodeAt(0) - 65;
          return oldIndex > index ? String.fromCharCode(oldIndex - 1 + 65) : a;
        });
    }

    form.setFieldValue('options', reindexed);
    form.setFieldValue('answer', newAnswer);
    form.setFieldValue('answers', newAnswers);
  };

  const updateOption = (index: number, text: string) => {
    const next = [...form.state.values.options];
    next[index] = { ...next[index], text };
    form.setFieldValue('options', next);
  };

  const toggleMultipleAnswer = (id: string) => {
    const current = form.state.values.answers;
    form.setFieldValue(
      'answers',
      current.includes(id) ? current.filter((a) => a !== id) : [...current, id].sort(),
    );
  };

  const insertBlank = (selectionStart?: number | null, selectionEnd?: number | null) => {
    const text = form.state.values.content;
    const start =
      typeof selectionStart === 'number' && selectionStart >= 0 ? selectionStart : text.length;
    const end = typeof selectionEnd === 'number' && selectionEnd >= start ? selectionEnd : start;
    const next = `${text.slice(0, start)} ___ ${text.slice(end)}`;
    form.setFieldValue('content', next);
  };

  const updateFillAnswer = (index: number, value: string) => {
    const currentBlankCount = countFillBlanks(form.state.values.content);
    const next = syncFillLength(
      form.state.values.fillAnswers,
      Math.max(currentBlankCount, index + 1),
    );
    next[index] = value;
    form.setFieldValue('fillAnswers', next);
  };

  const handleSubmit = async () => {
    const current = form.state.values;
    const validation = validateManualEntry(selectedBankId, {
      ...current,
      fillAnswers:
        current.type === 'fill'
          ? syncFillLength(current.fillAnswers, countFillBlanks(current.content))
          : current.fillAnswers,
    });

    if (!validation.ok) {
      setErrors(validation.errors);
      toast.error(validation.errors[0]);
      return;
    }

    setSubmitting(true);
    setErrors([]);
    try {
      const payload = buildManualEntrySubmitPayload(selectedBankId as number, {
        ...current,
        fillAnswers:
          current.type === 'fill'
            ? syncFillLength(current.fillAnswers, countFillBlanks(current.content))
            : current.fillAnswers,
      });
      await addQuestion(payload);
      if (selectedBankId) {
        void syncBankKnowledgeInBackground(selectedBankId);
      }
      await clearDraft();
      setDraftLoaded(false);
      form.reset({
        ...initialFormValues(),
        type: current.type,
      });
      toast.success('题目提交成功，可继续录入下一题');
    } catch (err) {
      const msg = errorMessage(err, '提交失败，请重试');
      setErrors([msg]);
      toast.error(msg);
    } finally {
      setSubmitting(false);
    }
  };

  const handleSaveDraft = async () => {
    setSavingDraft(true);
    try {
      const current = form.state.values;
      const draftData: DraftData = {
        type: current.type,
        content: current.content,
        options: current.options,
        answer: current.answer,
        answers: current.answers,
        fillAnswers: current.fillAnswers,
        analysis: current.analysis,
        savedAt: new Date().toISOString(),
      };
      await saveDraft(draftData);
      toast.success('草稿已保存');
    } catch (err) {
      const msg = errorMessage(err, '保存草稿失败');
      setErrors([msg]);
      toast.error(msg);
    } finally {
      setSavingDraft(false);
    }
  };

  const handleDiscardDraft = async () => {
    try {
      await clearDraft();
    } catch {
      // 忽略清理失败
    }
    form.reset({
      ...initialFormValues(),
      type: form.state.values.type,
    });
    setDraftLoaded(false);
    setErrors([]);
    toast.info('已清空当前草稿');
  };

  const navigateBack = () =>
    void navigate({
      to: '/question-preview',
      search: selectedBankId ? { bankId: selectedBankId } : {},
    });

  const handleBack = () => {
    if (isDirty) {
      setLeaveConfirmOpen(true);
      return;
    }
    navigateBack();
  };

  const selectedBank = banks.find((bank) => bank.id === selectedBankId);
  const currentQuestionType = questionTypes.find((type) => type.id === activeTab);

  const hasValidOptions = formData.options.filter((o) => o.text.trim() !== '').length >= 2;
  const hasAnswer =
    activeTab === 'single'
      ? Boolean(formData.answer)
      : activeTab === 'multiple'
        ? formData.answers.length > 0
        : activeTab === 'boolean'
          ? Boolean(formData.answer)
          : activeTab === 'fill'
            ? blankCount > 0 &&
              formData.fillAnswers.slice(0, blankCount).every((a) => a.trim() !== '')
            : true;

  return {
    form,
    banks,
    selectedBankId,
    setSelectedBankId,
    activeTab,
    formData,
    setFormData,
    errors,
    submitting,
    savingDraft,
    draftLoaded,
    blankCount,
    selectedBank,
    currentQuestionType,
    isDirty,
    hasValidOptions,
    hasAnswer,
    leaveConfirmOpen,
    setLeaveConfirmOpen,
    handleTabChange,
    addOption,
    removeOption,
    updateOption,
    toggleMultipleAnswer,
    insertBlank,
    updateFillAnswer,
    handleSubmit,
    handleSaveDraft,
    handleDiscardDraft,
    handleBack,
    navigateBack,
  };
};
