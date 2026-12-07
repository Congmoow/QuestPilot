import type { SVGAttributes } from 'react';

type IconSvgProps = SVGAttributes<SVGElement> & {
  size?: number;
};

const BaseSvg = ({ size = 20, children, ...props }: IconSvgProps) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.6"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    {...props}
  >
    {children}
  </svg>
);

/** 极简黑白几何品牌标识（Antigravity 风格单色图形） */
export const BrandLogoMark = ({ size = 20, ...props }: IconSvgProps) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    aria-hidden="true"
    {...props}
  >
    <path
      d="M5.2 19.5C7.3 14 9.7 5.2 12 5.2C14.3 5.2 16.7 14 18.8 19.5"
      stroke="currentColor"
      strokeWidth="2.1"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
    <path
      d="M8.4 14.6C10.5 13.2 13.5 13.2 15.6 14.6"
      stroke="currentColor"
      strokeWidth="1.9"
      strokeLinecap="round"
    />
  </svg>
);

/** 数据看板 4 个统计卡单色 SVG 图标 */
export const DashboardStatIcon = ({
  index = 0,
  size = 20,
  ...props
}: IconSvgProps & { index?: number }) => {
  switch (index % 4) {
    case 0:
      return (
        <BaseSvg size={size} {...props}>
          <rect x="4" y="4" width="12" height="14" rx="2" />
          <path d="M8 8h4" />
          <path d="M8 12h4" />
          <path d="M16 7h2a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2v-1" />
        </BaseSvg>
      );
    case 1:
      return (
        <BaseSvg size={size} {...props}>
          <rect x="3.5" y="4.5" width="17" height="16" rx="2" />
          <path d="M8 2.5v4" />
          <path d="M16 2.5v4" />
          <path d="M3.5 9.5h17" />
          <path d="M12 12.5v5" />
          <path d="M9.5 15h5" />
        </BaseSvg>
      );
    case 2:
      return (
        <BaseSvg size={size} {...props}>
          <path d="M4 19h16" />
          <path d="M7 15v-4" />
          <path d="M12 15V7" />
          <path d="M17 15v-6" />
        </BaseSvg>
      );
    default:
      return (
        <BaseSvg size={size} {...props}>
          <circle cx="12" cy="12" r="8.5" />
          <path d="m9 12.2 2 2 4.2-4.4" />
        </BaseSvg>
      );
  }
};

/** 题库卡片与随机练习卡片 7 种单色几何 SVG 图标 */
export const BankGlyphIcon = ({
  bankId = 0,
  size = 20,
  ...props
}: IconSvgProps & { bankId?: number }) => {
  const index = Math.abs(bankId * 9301 + 49297) % 7;
  switch (index) {
    case 0:
      return (
        <BaseSvg size={size} {...props}>
          <path d="M4 5.5A2.5 2.5 0 0 1 6.5 3H12v17H6.5A2.5 2.5 0 0 0 4 21V5.5Z" />
          <path d="M20 5.5A2.5 2.5 0 0 0 17.5 3H12v17h5.5a2.5 2.5 0 0 1 2.5 1V5.5Z" />
        </BaseSvg>
      );
    case 1:
      return (
        <BaseSvg size={size} {...props}>
          <path d="m12 3 8.5 4.5L12 12 3.5 7.5 12 3Z" />
          <path d="m3.5 12 8.5 4.5 8.5-4.5" />
          <path d="m3.5 16.5 8.5 4.5 8.5-4.5" />
        </BaseSvg>
      );
    case 2:
      return (
        <BaseSvg size={size} {...props}>
          <path d="m8 7-5 5 5 5" />
          <path d="m16 7 5 5-5 5" />
          <path d="m13.5 4.5-3 15" />
        </BaseSvg>
      );
    case 3:
      return (
        <BaseSvg size={size} {...props}>
          <circle cx="12" cy="12" r="8.5" />
          <path d="m15.2 8.8-2.2 5.4-5.4 2.2 2.2-5.4 5.4-2.2Z" />
        </BaseSvg>
      );
    case 4:
      return (
        <BaseSvg size={size} {...props}>
          <path d="M14.5 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V7.5L14.5 3Z" />
          <path d="M14 3v5h5" />
          <path d="M9 13h6" />
          <path d="M9 17h4" />
        </BaseSvg>
      );
    case 5:
      return (
        <BaseSvg size={size} {...props}>
          <rect x="4" y="4" width="6.5" height="6.5" rx="1.5" />
          <rect x="13.5" y="4" width="6.5" height="6.5" rx="1.5" />
          <rect x="4" y="13.5" width="6.5" height="6.5" rx="1.5" />
          <rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.5" />
        </BaseSvg>
      );
    default:
      return (
        <BaseSvg size={size} {...props}>
          <path d="M6 4.5A1.5 1.5 0 0 1 7.5 3h9A1.5 1.5 0 0 1 18 4.5V21l-6-3.5L6 21V4.5Z" />
          <path d="m9.5 10.5 1.7 1.7 3.3-3.4" />
        </BaseSvg>
      );
  }
};

/** AI 问答欢迎页 4 个快捷模板单色 SVG 图标 */
export const AiChatFeatureIcon = ({
  index = 0,
  size = 18,
  ...props
}: IconSvgProps & { index?: number }) => {
  switch (index % 4) {
    case 0:
      return (
        <BaseSvg size={size} {...props}>
          <path d="M5 4.5A1.5 1.5 0 0 1 6.5 3h7.5L19 8v11.5a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19.5v-15Z" />
          <path d="M14 3v5h5" />
          <path d="M8.5 12h7" />
          <path d="M8.5 16h4.5" />
        </BaseSvg>
      );
    case 1:
      return (
        <BaseSvg size={size} {...props}>
          <path d="M5 6h14" />
          <path d="M5 12h10" />
          <path d="M5 18h7" />
          <circle cx="18" cy="15.5" r="2.5" />
        </BaseSvg>
      );
    case 2:
      return (
        <BaseSvg size={size} {...props}>
          <circle cx="11" cy="11" r="6.5" />
          <path d="m20 20-4.2-4.2" />
          <path d="M11 8.5v3" />
          <path d="M11 14h.01" />
        </BaseSvg>
      );
    default:
      return (
        <BaseSvg size={size} {...props}>
          <path d="M12 3.5v4" />
          <path d="M12 16.5v4" />
          <path d="M3.5 12h4" />
          <path d="M16.5 12h4" />
          <circle cx="12" cy="12" r="3.2" />
        </BaseSvg>
      );
  }
};

/** AI 服务商极简黑白单色 SVG 图标 */
export const AiProviderMonochromeIcon = ({
  provider = 'custom',
  size = 18,
  ...props
}: IconSvgProps & { provider?: string }) => {
  switch (provider) {
    case 'openai':
      return (
        <BaseSvg size={size} {...props}>
          <circle cx="12" cy="12" r="3" />
          <path d="M12 3.5a4.5 4.5 0 0 1 4.2 6" />
          <path d="M19.4 7.8a4.5 4.5 0 0 1-3.1 6.7" />
          <path d="M19.4 16.2a4.5 4.5 0 0 1-7.4 1.3" />
          <path d="M12 20.5a4.5 4.5 0 0 1-4.2-6" />
          <path d="M4.6 16.2a4.5 4.5 0 0 1 3.1-6.7" />
          <path d="M4.6 7.8A4.5 4.5 0 0 1 12 6.5" />
        </BaseSvg>
      );
    case 'anthropic':
      return (
        <BaseSvg size={size} {...props}>
          <path d="M5.5 18.5 10 5.5l4.5 13" />
          <path d="M7.2 14h5.6" />
          <path d="M14.5 5.5 19 18.5" />
        </BaseSvg>
      );
    case 'gemini':
      return (
        <BaseSvg size={size} {...props}>
          <path d="M12 3c.7 5 4 8.3 9 9-5 .7-8.3 4-9 9-.7-5-4-8.3-9-9 5-.7 8.3-4 9-9Z" />
        </BaseSvg>
      );
    case 'deepseek':
      return (
        <BaseSvg size={size} {...props}>
          <circle cx="12" cy="12" r="8" />
          <path d="M7.5 13.5c1.5-2.5 4-3.5 6.5-2.5 1 .4 1.8 1.2 2.5 2.5" />
          <circle cx="14" cy="9.5" r="1" fill="currentColor" stroke="none" />
        </BaseSvg>
      );
    case 'qwen':
      return (
        <BaseSvg size={size} {...props}>
          <path d="m12 3.5 7.5 4.25v8.5L12 20.5l-7.5-4.25v-8.5L12 3.5Z" />
          <path d="M12 8.5v7" />
          <path d="M8.5 12h7" />
        </BaseSvg>
      );
    case 'moonshot':
      return (
        <BaseSvg size={size} {...props}>
          <path d="M18.5 14.5A7.5 7.5 0 1 1 9.5 5.5a6 6 0 0 0 9 9Z" />
        </BaseSvg>
      );
    case 'zhipu':
      return (
        <BaseSvg size={size} {...props}>
          <path d="M6.5 6.5h11l-11 11h11" />
        </BaseSvg>
      );
    case 'doubao':
      return (
        <BaseSvg size={size} {...props}>
          <path d="M5 10.5C5 7 8 4.5 12 4.5s7 2.5 7 6c0 3.2-2.7 5.8-6.4 6l-3.6 2.8v-3C6.6 15.5 5 13.2 5 10.5Z" />
          <path d="M9.5 10.5h.01" />
          <path d="M14.5 10.5h.01" />
        </BaseSvg>
      );
    default:
      return (
        <BaseSvg size={size} {...props}>
          <circle cx="12" cy="12" r="8" />
          <path d="M9 12a3 3 0 1 1 6 0" />
          <circle cx="12" cy="12" r="1.2" fill="currentColor" stroke="none" />
        </BaseSvg>
      );
  }
};

/** 错题本空态极简黑白线稿 SVG */
export const WrongBookEmptySvg = ({ size = 96, ...props }: IconSvgProps) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 96 96"
    fill="none"
    aria-hidden="true"
    {...props}
  >
    <rect
      x="16"
      y="14"
      width="56"
      height="68"
      rx="10"
      stroke="currentColor"
      strokeWidth="2"
      opacity="0.9"
    />
    <path
      d="M28 32h28"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      opacity="0.55"
    />
    <path
      d="M28 44h22"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      opacity="0.35"
    />
    <path
      d="M28 56h16"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      opacity="0.25"
    />
    <circle cx="66" cy="66" r="16" fill="var(--color-card)" stroke="currentColor" strokeWidth="2" />
    <path
      d="m59.5 66.2 4.3 4.3 8.7-8.7"
      stroke="currentColor"
      strokeWidth="2.2"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

/** 解析结果空态极简黑白线稿 SVG */
export const ParseEmptySvg = ({ size = 96, ...props }: IconSvgProps) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width={size}
    height={size}
    viewBox="0 0 96 96"
    fill="none"
    aria-hidden="true"
    {...props}
  >
    <rect
      x="14"
      y="16"
      width="68"
      height="64"
      rx="10"
      stroke="currentColor"
      strokeWidth="2"
      opacity="0.85"
    />
    <path d="M14 31h68" stroke="currentColor" strokeWidth="1.8" opacity="0.25" />
    <circle cx="24" cy="23.5" r="2" fill="currentColor" opacity="0.4" />
    <circle cx="32" cy="23.5" r="2" fill="currentColor" opacity="0.4" />
    <circle cx="40" cy="23.5" r="2" fill="currentColor" opacity="0.4" />
    <path
      d="M34 47 26 55l8 8"
      stroke="currentColor"
      strokeWidth="2.2"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
    <path
      d="m62 47 8 8-8 8"
      stroke="currentColor"
      strokeWidth="2.2"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
    <path
      d="m52 44-8 22"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      opacity="0.55"
    />
  </svg>
);
