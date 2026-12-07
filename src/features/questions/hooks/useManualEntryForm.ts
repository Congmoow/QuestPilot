import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { toast } from 'sonner';
import { saveDraft, loadDraft, clearDraft } from '../../../api';
import type { CreateQuestionInput, DraftData, QuestionOption, QuestionType } from '../../../api';
import { countFillBlanks } from '../../../lib/fillBlank';
import { useQuestionBanks } from '../../../contexts/QuestionBankContext';
import { useQuestions } from '../../../contexts/QuestionContext';

export type ManualEntryFormData = {
  content: string;
  options: QuestionOption[];
  answer: string;
  answers: string[];
  fillAnswers: string[];
  analysis: string;
};

type ManualEntrySubmitData = CreateQuestionInput & { bankId: number };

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

export const questionTypes: QuestionTypeTab[] = [
  { id: 'single', label: '单选题' },
  { id: 'multiple', label: '多选题' },
  { id: 'boolean', label: '判断题' },
  { id: 'fill', label: '填空题' },
  { id: 'short', label: '简答题' },
];

const errorMessage = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

export const useManualEntryForm = () => {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const bankIdFromUrl = searchParams.get('bankId');
  const { banks } = useQuestionBanks();
  const { addQuestion, currentBankId } = useQuestions();

  const [selectedBankId, setSelectedBankId] = useState<number | null>(null);
  const [activeTab, setActiveTab] = useState<QuestionType>('single');
  const [formData, setFormData] = useState<ManualEntryFormData>(() => initialFormData());
  const [errors, setErrors] = useState<string[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const [savingDraft, setSavingDraft] = useState(false);
  const [draftLoaded, setDraftLoaded] = useState(false);
  const [leaveConfirmOpen, setLeaveConfirmOpen] = useState(false);
  const draftBannerTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    if (bankIdFromUrl) {
      setSelectedBankId(parseInt(bankIdFromUrl, 10));
    } else if (currentBankId) {
      setSelectedBankId(currentBankId);
    } else if (banks.length === 1) {
      setSelectedBankId(banks[0].id);
    }
  }, [bankIdFromUrl, currentBankId, banks]);

  useEffect(() => {
    const restoreDraft = async () => {
      try {
        const draft = await loadDraft();
        if (draft) {
          setActiveTab(draft.type || 'single');
          setFormData((prev) => ({
            ...prev,
            content: draft.content || '',
            options: draft.options && draft.options.length >= 2 ? draft.options : prev.options,
            answer: draft.answer || '',
            answers: draft.answers || [],
            fillAnswers: draft.fillAnswers || [],
            analysis: draft.analysis || '',
          }));
          setDraftLoaded(true);
        }
      } catch (err) {
        console.error('恢复草稿失败:', err);
      }
    };
    void restoreDraft();
    const timer = draftBannerTimerRef.current;
    return () => {
      if (timer) clearTimeout(timer);
    };
  }, []);

  const blankCount = useMemo(() => countFillBlanks(formData.content), [formData.content]);

  useEffect(() => {
    if (activeTab === 'fill') {
      setFormData((prev) => {
        const newFillAnswers = [...prev.fillAnswers];
        while (newFillAnswers.length < blankCount) newFillAnswers.push('');
        if (newFillAnswers.length > blankCount) newFillAnswers.length = blankCount;
        return { ...prev, fillAnswers: newFillAnswers };
      });
    }
  }, [blankCount, activeTab]);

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
    const prevTab = activeTab;
    setActiveTab(nextTab);
    setErrors([]);
    setFormData((prev) => {
      // 单选与多选互切时尽量保留已选答案
      if (prevTab === 'single' && nextTab === 'multiple') {
        return { ...prev, answers: prev.answer ? [prev.answer] : [], answer: '', fillAnswers: [] };
      }
      if (prevTab === 'multiple' && nextTab === 'single') {
        return { ...prev, answer: prev.answers[0] || '', answers: [], fillAnswers: [] };
      }
      return { ...prev, answer: '', answers: [], fillAnswers: [] };
    });
  };

  const addOption = () => {
    if (formData.options.length >= 8) return;
    const nextId = String.fromCharCode(65 + formData.options.length);
    setFormData((prev) => ({
      ...prev,
      options: [...prev.options, { id: nextId, text: '' }],
    }));
  };

  const removeOption = (index: number) => {
    if (formData.options.length <= 2) return;
    const removedId = formData.options[index].id;
    const newOptions = formData.options.filter((_, i) => i !== index);
    const reindexed = newOptions.map((opt, i) => ({ ...opt, id: String.fromCharCode(65 + i) }));

    let newAnswer = formData.answer;
    let newAnswers = formData.answers;

    if (activeTab === 'single') {
      if (formData.answer === removedId) {
        newAnswer = '';
      } else if (formData.answer) {
        const answerIdx = formData.options.findIndex((o) => o.id === formData.answer);
        if (answerIdx > index) {
          newAnswer = String.fromCharCode(65 + answerIdx - 1);
        }
      }
    }
    if (activeTab === 'multiple') {
      newAnswers = formData.answers
        .filter((a) => a !== removedId)
        .map((a) => {
          const oldIndex = a.charCodeAt(0) - 65;
          return oldIndex > index ? String.fromCharCode(oldIndex - 1 + 65) : a;
        });
    }

    setFormData((prev) => ({
      ...prev,
      options: reindexed,
      answer: newAnswer,
      answers: newAnswers,
    }));
  };

  const updateOption = (index: number, text: string) => {
    setFormData((prev) => {
      const newOptions = [...prev.options];
      newOptions[index] = { ...newOptions[index], text };
      return { ...prev, options: newOptions };
    });
  };

  const toggleMultipleAnswer = (id: string) => {
    setFormData((prev) => {
      const current = prev.answers;
      return {
        ...prev,
        answers: current.includes(id) ? current.filter((a) => a !== id) : [...current, id].sort(),
      };
    });
  };

  const insertBlank = (selectionStart?: number | null, selectionEnd?: number | null) => {
    setFormData((prev) => {
      const text = prev.content;
      const start =
        typeof selectionStart === 'number' && selectionStart >= 0 ? selectionStart : text.length;
      const end = typeof selectionEnd === 'number' && selectionEnd >= start ? selectionEnd : start;
      const next = `${text.slice(0, start)} ___ ${text.slice(end)}`;
      return { ...prev, content: next };
    });
  };

  const updateFillAnswer = (index: number, value: string) => {
    setFormData((prev) => {
      const newFillAnswers = [...prev.fillAnswers];
      newFillAnswers[index] = value;
      return { ...prev, fillAnswers: newFillAnswers };
    });
  };

  const validateForm = (): boolean => {
    const newErrors: string[] = [];
    if (!selectedBankId) newErrors.push('请选择题库');
    if (!formData.content || formData.content.trim() === '') newErrors.push('题干内容不能为空');

    switch (activeTab) {
      case 'single': {
        const valid = formData.options.filter((opt) => opt.text.trim() !== '');
        if (valid.length < 2) newErrors.push('单选题至少需要 2 个非空选项');
        if (!formData.answer) {
          newErrors.push('请选择正确答案');
        } else {
          const targetOpt = formData.options.find((opt) => opt.id === formData.answer);
          if (!targetOpt || targetOpt.text.trim() === '') {
            newErrors.push('所选正确答案对应的选项内容不能为空');
          }
        }
        break;
      }
      case 'multiple': {
        const valid = formData.options.filter((opt) => opt.text.trim() !== '');
        if (valid.length < 2) newErrors.push('多选题至少需要 2 个非空选项');
        if (formData.answers.length === 0) {
          newErrors.push('请选择至少一个正确答案');
        } else {
          const hasEmptyAnswer = formData.answers.some((id) => {
            const targetOpt = formData.options.find((opt) => opt.id === id);
            return !targetOpt || targetOpt.text.trim() === '';
          });
          if (hasEmptyAnswer) {
            newErrors.push('所选正确答案包含空白选项，请填写内容或取消勾选');
          }
        }
        break;
      }
      case 'boolean':
        if (!formData.answer) newErrors.push('请选择正确答案');
        break;
      case 'fill': {
        if (blankCount === 0) {
          newErrors.push('填空题题干中必须包含至少一个空栏标记（___、＿＿、（ ）或 ( )）');
        }
        const emptyFill = formData.fillAnswers.filter(
          (a, i) => i < blankCount && (!a || a.trim() === ''),
        );
        if (emptyFill.length > 0) newErrors.push('请填写所有空栏的答案');
        break;
      }
    }

    setErrors(newErrors);
    if (newErrors.length > 0) {
      toast.error(newErrors[0]);
      return false;
    }
    return true;
  };

  const buildSubmitData = (): ManualEntrySubmitData => {
    if (selectedBankId === null) throw new Error('请选择题库');
    const data: ManualEntrySubmitData = {
      bankId: selectedBankId,
      type: activeTab,
      content: formData.content.trim(),
      answer: '',
      analysis: formData.analysis.trim() || null,
    };

    if (activeTab === 'single' || activeTab === 'multiple') {
      // 过滤空选项后按 A/B/C... 连续重编号，并同步重映射答案字母，避免跳号或越界
      const nonEmpty = formData.options.filter((opt) => opt.text.trim() !== '');
      const idMap = new Map<string, string>();
      const reindexed = nonEmpty.map((opt, idx) => {
        const newId = String.fromCharCode(65 + idx);
        idMap.set(opt.id, newId);
        return { id: newId, text: opt.text.trim() };
      });
      data.options = reindexed;
      if (activeTab === 'single') {
        data.answer = idMap.get(formData.answer) || formData.answer;
      } else {
        data.answer = formData.answers
          .map((id) => idMap.get(id))
          .filter((id): id is string => Boolean(id))
          .sort()
          .join('|');
      }
    } else if (activeTab === 'boolean') {
      data.answer = formData.answer;
    } else if (activeTab === 'fill') {
      data.answer = formData.fillAnswers
        .slice(0, blankCount)
        .map((a) => a.trim())
        .join('|');
    } else if (activeTab === 'short') {
      data.answer = formData.answer.trim();
    }

    return data;
  };

  const handleSubmit = async () => {
    if (!validateForm()) return;
    setSubmitting(true);
    setErrors([]);
    try {
      const data = buildSubmitData();
      await addQuestion(data);
      await clearDraft();
      setDraftLoaded(false);
      setFormData(initialFormData());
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
      const draftData: DraftData = {
        type: activeTab,
        content: formData.content,
        options: formData.options,
        answer: formData.answer,
        answers: formData.answers,
        fillAnswers: formData.fillAnswers,
        analysis: formData.analysis,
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
    setFormData(initialFormData());
    setDraftLoaded(false);
    setErrors([]);
    toast.info('已清空当前草稿');
  };

  const navigateBack = () =>
    navigate(selectedBankId ? `/question-preview?bankId=${selectedBankId}` : '/question-preview');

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
