import { Suspense, lazy, useState, type ComponentType } from 'react';
import {
  createHashHistory,
  createRootRoute,
  createRoute,
  createRouter,
  redirect,
} from '@tanstack/react-router';
import { z } from 'zod';
import Layout from '../components/Layout';
import TitleBar from '../components/TitleBar';
import { Toaster, TooltipProvider } from '../components/ui';
import { useDbChangeSync } from '../entities/db/useDbChangeSync';
import { cn } from '../lib/utils';
import { QUESTION_TYPE_IDS } from '../lib/questionTypes';
import * as m from '../paraglide/messages';
import { useLocale } from '../shared/i18n/locale';

const Dashboard = lazy(() => import('../pages/Dashboard'));
const ManualEntry = lazy(() => import('../pages/ManualEntry'));
const CsvImport = lazy(() => import('../pages/CsvImport'));
const AiImport = lazy(() => import('../pages/AiImport'));
const Practice = lazy(() => import('../pages/Practice'));
const WrongBook = lazy(() => import('../pages/WrongBook'));
const QuestionPreview = lazy(() => import('../pages/QuestionPreview'));
const Settings = lazy(() => import('../pages/Settings'));
const AiChat = lazy(() => import('../pages/AiChat'));
const ActivityLogs = lazy(() => import('../pages/ActivityLogs'));

export const questionPreviewSearchSchema = z.object({
  bankId: z.coerce.number().int().positive().optional().catch(undefined),
  page: z.coerce.number().int().positive().optional().catch(undefined),
  type: z.enum(QUESTION_TYPE_IDS).optional().catch(undefined),
  q: z.string().optional().catch(undefined),
});

export const bankScopedSearchSchema = z.object({
  bankId: z.coerce.number().int().positive().optional().catch(undefined),
});

export const wrongBookSearchSchema = z.object({
  bankId: z.coerce.number().int().positive().optional().catch(undefined),
  page: z.coerce.number().int().positive().optional().catch(undefined),
});

export const settingsSearchSchema = z.object({
  tab: z
    .enum(['appearance', 'api', 'wrong-book', 'prompts', 'migration', 'mcp'])
    .optional()
    .catch(undefined),
});

export type QuestionPreviewSearch = z.infer<typeof questionPreviewSearchSchema>;
export type BankScopedSearch = z.infer<typeof bankScopedSearchSchema>;
export type WrongBookSearch = z.infer<typeof wrongBookSearchSchema>;
export type SettingsSearch = z.infer<typeof settingsSearchSchema>;

const PageFallback = () => {
  const { t } = useLocale();
  return (
    <div className="flex min-h-[320px] items-center justify-center text-sm font-semibold text-gray-400 dark:text-gray-500">
      {t(m.common_loading)}
    </div>
  );
};

const withLazyPage = (Component: ComponentType) => {
  const LazyPage = () => (
    <Suspense fallback={<PageFallback />}>
      <Component />
    </Suspense>
  );
  return LazyPage;
};

function RootShell() {
  useDbChangeSync();
  const [isMaximized, setIsMaximized] = useState(false);

  return (
    <TooltipProvider delayDuration={250}>
      <div
        className={cn(
          'flex h-dvh flex-col overflow-hidden bg-canvas',
          !isMaximized && 'rounded-xl',
        )}
      >
        <Toaster />
        <TitleBar onMaximizedChange={setIsMaximized} />
        <div className="flex-1 overflow-hidden">
          <Layout />
        </div>
      </div>
    </TooltipProvider>
  );
}

const rootRoute = createRootRoute({
  component: RootShell,
});

const indexRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/',
  beforeLoad: () => {
    throw redirect({ to: '/dashboard', replace: true });
  },
});

export const dashboardRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/dashboard',
  component: withLazyPage(Dashboard),
});

export const questionPreviewRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/question-preview',
  validateSearch: (search) => questionPreviewSearchSchema.parse(search),
  component: withLazyPage(QuestionPreview),
});

export const manualEntryRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/manual-entry',
  validateSearch: (search) => bankScopedSearchSchema.parse(search),
  component: withLazyPage(ManualEntry),
});

export const csvImportRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/csv-import',
  validateSearch: (search) => bankScopedSearchSchema.parse(search),
  component: withLazyPage(CsvImport),
});

export const aiImportRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/ai-import',
  component: withLazyPage(AiImport),
});

export const practiceRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/practice',
  component: withLazyPage(Practice),
});

export const wrongBookRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/wrong-book',
  validateSearch: (search) => wrongBookSearchSchema.parse(search),
  component: withLazyPage(WrongBook),
});

export const aiChatRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/ai-chat',
  component: withLazyPage(AiChat),
});

export const activityLogsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/activity-logs',
  component: withLazyPage(ActivityLogs),
});

export const settingsRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: '/settings',
  validateSearch: (search) => settingsSearchSchema.parse(search),
  component: withLazyPage(Settings),
});

const routeTree = rootRoute.addChildren([
  indexRoute,
  dashboardRoute,
  questionPreviewRoute,
  manualEntryRoute,
  csvImportRoute,
  aiImportRoute,
  practiceRoute,
  wrongBookRoute,
  aiChatRoute,
  activityLogsRoute,
  settingsRoute,
]);

const hashHistory = createHashHistory();

export const router = createRouter({
  routeTree,
  history: hashHistory,
  defaultNotFoundComponent: withLazyPage(Dashboard),
});

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}
