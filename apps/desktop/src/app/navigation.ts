import type { ComponentType } from 'react';
import {
  DuotoneBookBookmark,
  DuotoneChatsCircle,
  DuotoneClockCounterClockwise,
  DuotoneFiles,
  DuotoneNotebook,
  DuotonePlayCircle,
  DuotoneSlidersHorizontal,
  DuotoneSquaresFour,
  DuotoneUploadSimple,
} from '../components/MinimalIcons';
import {
  SidebarActivityLogsIcon,
  SidebarAiChatIcon,
  SidebarAiImportIcon,
  SidebarDashboardIcon,
  SidebarPracticeIcon,
  SidebarQuestionBankIcon,
  SidebarWrongBookIcon,
} from '../components/SidebarIcons';
import * as m from '../paraglide/messages';
import type { LocaleCode } from '../shared/i18n/locale';

export type AppNavPath =
  | '/dashboard'
  | '/question-preview'
  | '/practice'
  | '/wrong-book'
  | '/ai-import'
  | '/csv-import'
  | '/manual-entry'
  | '/ai-chat'
  | '/activity-logs'
  | '/settings';

type LabelMessageFn = (inputs?: Record<string, never>, options?: { locale?: LocaleCode }) => string;

type NavIcon = ComponentType<{ size?: number; className?: string }>;

export interface AppNavItem {
  path: AppNavPath;
  label: LabelMessageFn;
  description: string;
  keywords: string;
  paletteIcon: NavIcon;
  sidebar?: {
    icon: NavIcon;
    matchPaths?: readonly string[];
  };
}

/**
 * 全站唯一的路由导航注册表，同时驱动左侧栏与 Ctrl/Cmd+K 命令面板。
 */
export const APP_NAV_ITEMS: readonly AppNavItem[] = [
  {
    path: '/dashboard',
    label: m.nav_dashboard,
    description: '查看多维学习数据与可视化图表',
    keywords: 'dashboard home 首页 看板 统计 图表',
    paletteIcon: DuotoneSquaresFour,
    sidebar: { icon: SidebarDashboardIcon },
  },
  {
    path: '/question-preview',
    label: m.nav_question_preview,
    description: '浏览和管理题目',
    keywords: 'bank question 题库预览 题库 题目 列表',
    paletteIcon: DuotoneFiles,
    sidebar: {
      icon: SidebarQuestionBankIcon,
      matchPaths: ['/question-preview', '/manual-entry', '/csv-import'],
    },
  },
  {
    path: '/practice',
    label: m.nav_practice,
    description: '开始随机刷题练习',
    keywords: 'practice quiz 随机练题 刷题 练习 测验',
    paletteIcon: DuotonePlayCircle,
    sidebar: { icon: SidebarPracticeIcon },
  },
  {
    path: '/wrong-book',
    label: m.nav_wrong_book,
    description: '复习做错的题目',
    keywords: 'wrong book 错题本 错题 复习',
    paletteIcon: DuotoneBookBookmark,
    sidebar: { icon: SidebarWrongBookIcon },
  },
  {
    path: '/ai-import',
    label: m.nav_ai_import,
    description: 'AI 解析题目、JSON 与 TOML 批量导入',
    keywords: 'ai json toml import 题目导入 导入 解析',
    paletteIcon: DuotoneUploadSimple,
    sidebar: { icon: SidebarAiImportIcon },
  },
  {
    path: '/csv-import',
    label: m.nav_csv_import,
    description: '下载 CSV 模板并批量导入题目',
    keywords: 'csv template import 表格导入 模板 导入 表格',
    paletteIcon: DuotoneUploadSimple,
  },
  {
    path: '/manual-entry',
    label: m.nav_manual_entry,
    description: '手动添加单道题目',
    keywords: 'manual entry add 手动录入 新建 录题',
    paletteIcon: DuotoneNotebook,
  },
  {
    path: '/ai-chat',
    label: m.nav_ai_chat,
    description: '与 AI 进行题目问答',
    keywords: 'ai chat AI问答 问答 对话 助手',
    paletteIcon: DuotoneChatsCircle,
    sidebar: { icon: SidebarAiChatIcon },
  },
  {
    path: '/activity-logs',
    label: m.nav_activity_logs,
    description: '查看操作历史、练习动态与变更时间线',
    keywords: 'logs activity history 操作日志 日志 动态 历史',
    paletteIcon: DuotoneClockCounterClockwise,
    sidebar: { icon: SidebarActivityLogsIcon },
  },
  {
    path: '/settings',
    label: m.nav_settings,
    description: '配置 AI、主题与应用偏好',
    keywords: 'settings config api theme key 系统设置 设置 主题',
    paletteIcon: DuotoneSlidersHorizontal,
  },
];

export const SIDEBAR_NAV_ITEMS = APP_NAV_ITEMS.filter(
  (item): item is AppNavItem & { sidebar: NonNullable<AppNavItem['sidebar']> } =>
    Boolean(item.sidebar),
);
