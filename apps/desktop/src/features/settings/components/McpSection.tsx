import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, Copy, Eye, EyeOff, Power, RefreshCw, ShieldCheck } from 'lucide-react';
import { toast } from 'sonner';
import { getMcpStatus, rotateMcpToken, startMcpServer, stopMcpServer } from '../../../api';
import { queryKeys } from '../../../api/queryKeys';
import { ActionButton, Field, SurfaceCard, TextInput } from '../../../components/ui';

const READONLY_TOOLS = [
  { name: 'list_banks', desc: '列出本地全部题库与题数' },
  { name: 'search_questions', desc: '本地语义向量 + 全文检索题目' },
  { name: 'get_due_reviews', desc: '查询 FSRS-5 到期待复习队列' },
  { name: 'get_wrong_book', desc: '分页读取错题本条目' },
  { name: 'get_knowledge_mastery', desc: '查询知识点 BKT 掌握度分布' },
];

const McpSection = ({ embedded = false }: { embedded?: boolean }) => {
  const qc = useQueryClient();
  const [portInput, setPortInput] = useState('38421');
  const [showToken, setShowToken] = useState(false);
  const [copiedKey, setCopiedKey] = useState<'token' | 'config' | null>(null);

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

  const copyText = async (text: string, key: 'token' | 'config') => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      toast.success(key === 'token' ? '已复制 Bearer Token' : '已复制 MCP 客户端配置');
      setTimeout(() => setCopiedKey(null), 1800);
    } catch {
      toast.error('复制失败，请手动选中复制');
    }
  };

  const running = status?.running ?? false;
  const endpoint = status?.endpoint ?? `http://127.0.0.1:${portInput}/mcp`;
  const token = status?.token ?? '';
  const maskedToken = token ? `${token.slice(0, 8)}••••••••••••${token.slice(-6)}` : '—';

  const mcpClientSnippet = JSON.stringify(
    {
      mcpServers: {
        questpilot: {
          url: endpoint,
          headers: {
            Authorization: `Bearer ${token || '<TOKEN>'}`,
          },
        },
      },
    },
    null,
    2,
  );

  const body = (
    <div className="space-y-5">
      <div className="rounded-xl border border-gray-200/80 bg-gray-50/70 p-4 dark:border-[#292929] dark:bg-[#121212]">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <ShieldCheck className="size-5 shrink-0 text-emerald-600 dark:text-emerald-400" />
            <div>
              <div className="flex items-center gap-2">
                <span className="text-sm font-semibold text-gray-900 dark:text-gray-100">
                  127.0.0.1 本地只读 MCP 服务
                </span>
                <span
                  className={
                    running
                      ? 'rounded-full bg-emerald-100 px-2 py-0.5 text-[11px] font-semibold text-emerald-700 dark:bg-emerald-950/60 dark:text-emerald-300'
                      : 'rounded-full bg-gray-200 px-2 py-0.5 text-[11px] font-semibold text-gray-600 dark:bg-[#2a2a2a] dark:text-gray-400'
                  }
                >
                  {running ? '运行中' : '已关闭（默认）'}
                </span>
              </div>
              <p className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
                仅监听本地回环地址，强制 Bearer Token 鉴权且只暴露只读工具，供外部 AI
                客户端安全查阅本地题库与错题。
              </p>
            </div>
          </div>

          <ActionButton
            variant={running ? 'danger' : 'primary'}
            icon={Power}
            loading={startMutation.isPending || stopMutation.isPending || isLoading}
            onClick={() => (running ? stopMutation.mutate() : startMutation.mutate())}
          >
            {running ? '停止服务' : '开启本地 MCP'}
          </ActionButton>
        </div>

        <div className="mt-4 grid grid-cols-1 gap-3 sm:grid-cols-2">
          <Field label="监听端口（仅 127.0.0.1）">
            <TextInput
              type="number"
              min={1024}
              max={65535}
              value={running ? String(status?.port ?? 38421) : portInput}
              disabled={running}
              onChange={(e) => setPortInput(e.target.value)}
            />
          </Field>

          <Field label="端点地址与调用计数">
            <div className="flex h-10 items-center justify-between rounded-control border border-gray-200 bg-white px-3 text-xs font-mono text-gray-700 dark:border-[#2e2e2e] dark:bg-[#1a1a1a] dark:text-gray-300">
              <span className="truncate">{endpoint}</span>
              <span className="ml-2 shrink-0 text-gray-400">
                {status?.requestCount ?? 0} 次调用
              </span>
            </div>
          </Field>
        </div>
      </div>

      <div className="space-y-2.5">
        <div className="flex items-center justify-between">
          <span className="text-xs font-semibold text-gray-700 dark:text-gray-300">
            访问密钥（Bearer Token）
          </span>
          <div className="flex items-center gap-1.5">
            <ActionButton
              size="sm"
              variant="secondary"
              icon={showToken ? EyeOff : Eye}
              onClick={() => setShowToken((v) => !v)}
            >
              {showToken ? '隐藏' : '显示'}
            </ActionButton>
            <ActionButton
              size="sm"
              variant="secondary"
              icon={copiedKey === 'token' ? Check : Copy}
              disabled={!token}
              onClick={() => void copyText(token, 'token')}
            >
              复制
            </ActionButton>
            <ActionButton
              size="sm"
              variant="secondary"
              icon={RefreshCw}
              loading={rotateMutation.isPending}
              onClick={() => rotateMutation.mutate()}
            >
              轮换密钥
            </ActionButton>
          </div>
        </div>
        <div className="rounded-lg border border-gray-200 bg-gray-50 px-3 py-2 font-mono text-xs text-gray-700 break-all dark:border-[#2b2b2b] dark:bg-[#121212] dark:text-gray-300">
          {showToken ? token || '—' : maskedToken}
        </div>
      </div>

      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <span className="text-xs font-semibold text-gray-700 dark:text-gray-300">
            客户端连接配置示例（JSON-RPC 2.0）
          </span>
          <ActionButton
            size="sm"
            variant="secondary"
            icon={copiedKey === 'config' ? Check : Copy}
            onClick={() => void copyText(mcpClientSnippet, 'config')}
          >
            复制 JSON
          </ActionButton>
        </div>
        <pre className="overflow-x-auto rounded-lg border border-gray-200 bg-gray-50 p-3 font-mono text-[11px] leading-relaxed text-gray-700 dark:border-[#2b2b2b] dark:bg-[#121212] dark:text-gray-300">
          {mcpClientSnippet}
        </pre>
      </div>

      <div className="space-y-2">
        <span className="text-xs font-semibold text-gray-700 dark:text-gray-300">
          已开放的只读 MCP 工具（{READONLY_TOOLS.length} 个）
        </span>
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          {READONLY_TOOLS.map((tool) => (
            <div
              key={tool.name}
              className="rounded-lg border border-gray-200/80 bg-white px-3 py-2 dark:border-[#292929] dark:bg-[#161616]"
            >
              <code className="text-xs font-semibold text-blue-600 dark:text-sky-400">
                {tool.name}
              </code>
              <p className="mt-0.5 text-[11px] text-gray-500 dark:text-gray-400">{tool.desc}</p>
            </div>
          ))}
        </div>
      </div>
    </div>
  );

  return embedded ? <div>{body}</div> : <SurfaceCard padding="p-6">{body}</SurfaceCard>;
};

export default McpSection;
