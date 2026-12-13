import type { SVGAttributes } from 'react';
import {
  DuotoneBookBookmark,
  DuotoneChatsCircle,
  DuotoneClockCounterClockwise,
  DuotoneFiles,
  DuotonePlayCircle,
  DuotoneSlidersHorizontal,
  DuotoneSquaresFour,
  DuotoneUploadSimple,
} from './MinimalIcons';

type SidebarIconProps = SVGAttributes<SVGElement> & { size?: number };

export const SidebarDashboardIcon = ({ size = 19, ...props }: SidebarIconProps) => (
  <DuotoneSquaresFour size={size} {...props} />
);

export const SidebarQuestionBankIcon = ({ size = 19, ...props }: SidebarIconProps) => (
  <DuotoneFiles size={size} {...props} />
);

export const SidebarPracticeIcon = ({ size = 19, ...props }: SidebarIconProps) => (
  <DuotonePlayCircle size={size} {...props} />
);

export const SidebarWrongBookIcon = ({ size = 19, ...props }: SidebarIconProps) => (
  <DuotoneBookBookmark size={size} {...props} />
);

export const SidebarAiImportIcon = ({ size = 19, ...props }: SidebarIconProps) => (
  <DuotoneUploadSimple size={size} {...props} />
);

export const SidebarAiChatIcon = ({ size = 19, ...props }: SidebarIconProps) => (
  <DuotoneChatsCircle size={size} {...props} />
);

export const SidebarActivityLogsIcon = ({ size = 19, ...props }: SidebarIconProps) => (
  <DuotoneClockCounterClockwise size={size} {...props} />
);

export const SidebarSettingsIcon = ({ size = 19, ...props }: SidebarIconProps) => (
  <DuotoneSlidersHorizontal size={size} {...props} />
);
