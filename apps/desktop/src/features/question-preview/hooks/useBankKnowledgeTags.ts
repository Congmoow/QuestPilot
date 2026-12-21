import { useEffect, useMemo } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import api from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import { syncBankKnowledgeInBackground } from '../../../entities/knowledge/autoClassify';

export function useBankKnowledgeTags(selectedBankId: number | null, bankTotal: number) {
  const qc = useQueryClient();

  const { data: knowledgePoints = [], refetch: refetchKnowledgePoints } = useQuery({
    queryKey: queryKeys.knowledge.list(selectedBankId ?? 0),
    queryFn: () => api.knowledge.list(selectedBankId as number).catch(() => []),
    enabled: selectedBankId !== null,
  });

  const { data: questionKnowledgeLinks = [], refetch: refetchKnowledgeLinks } = useQuery({
    queryKey: queryKeys.knowledge.questionLinks(selectedBankId ?? 0),
    queryFn: () => api.knowledge.listQuestionLinks(selectedBankId as number).catch(() => []),
    enabled: selectedBankId !== null,
  });

  useEffect(() => {
    if (selectedBankId === null || bankTotal <= 0) return;
    let cancelled = false;
    void syncBankKnowledgeInBackground(selectedBankId).then((res) => {
      if (!cancelled && res && (res.createdPoints > 0 || res.linkedQuestions > 0)) {
        void refetchKnowledgePoints();
        void refetchKnowledgeLinks();
      }
    });
    return () => {
      cancelled = true;
    };
  }, [selectedBankId, bankTotal, refetchKnowledgePoints, refetchKnowledgeLinks]);

  const kpNameById = useMemo(
    () => new Map(knowledgePoints.map((kp) => [kp.id, kp.name])),
    [knowledgePoints],
  );

  const kpIdsByQuestionId = useMemo(() => {
    const map = new Map<number, number[]>();
    for (const link of questionKnowledgeLinks) {
      const list = map.get(link.questionId);
      if (list) list.push(link.kpId);
      else map.set(link.questionId, [link.kpId]);
    }
    return map;
  }, [questionKnowledgeLinks]);

  const handleSaveQuestionKnowledgePoints = async (questionId: number, kpIds: number[]) => {
    await api.knowledge.linkQuestion(questionId, kpIds);
    await Promise.all([
      qc.invalidateQueries({ queryKey: queryKeys.knowledge.all() }),
      qc.invalidateQueries({ queryKey: queryKeys.dashboard.all() }),
      refetchKnowledgeLinks(),
    ]);
  };

  return {
    knowledgePoints,
    kpNameById,
    kpIdsByQuestionId,
    refetchKnowledgePoints,
    refetchKnowledgeLinks,
    handleSaveQuestionKnowledgePoints,
  };
}
