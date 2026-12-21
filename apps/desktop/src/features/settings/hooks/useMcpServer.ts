import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { toast } from 'sonner';
import { getMcpStatus, rotateMcpToken, startMcpServer, stopMcpServer } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';

export function useMcpServer(portInput: string) {
  const qc = useQueryClient();

  const { data: status, isLoading } = useQuery({
    queryKey: queryKeys.mcp.status(),
    queryFn: getMcpStatus,
  });

  const startMutation = useMutation({
    mutationFn: () => {
      const parsed = Number.parseInt(portInput, 10);
      const validPort =
        Number.isFinite(parsed) && parsed >= 1024 && parsed <= 65535 ? parsed : 38421;
      return startMcpServer(validPort);
    },
    onSuccess: (next) => {
      qc.setQueryData(queryKeys.mcp.status(), next);
      toast.success(`本地 MCP 服务已监听 ${next.endpoint}`);
    },
    onError: (err) => {
      toast.error(err instanceof Error ? err.message : '启动 MCP 服务失败');
    },
  });

  const stopMutation = useMutation({
    mutationFn: stopMcpServer,
    onSuccess: (next) => {
      qc.setQueryData(queryKeys.mcp.status(), next);
      toast.success('本地 MCP 服务已停止');
    },
    onError: (err) => {
      toast.error(err instanceof Error ? err.message : '停止 MCP 服务失败');
    },
  });

  const rotateMutation = useMutation({
    mutationFn: rotateMcpToken,
    onSuccess: (next) => {
      qc.setQueryData(queryKeys.mcp.status(), next);
      toast.success('已轮换 Bearer Token，旧凭证立即失效');
    },
    onError: (err) => {
      toast.error(err instanceof Error ? err.message : '轮换 Token 失败');
    },
  });

  return {
    status,
    isLoading,
    starting: startMutation.isPending,
    stopping: stopMutation.isPending,
    rotating: rotateMutation.isPending,
    startServer: () => startMutation.mutate(),
    stopServer: () => stopMutation.mutate(),
    rotateToken: () => rotateMutation.mutate(),
  };
}
