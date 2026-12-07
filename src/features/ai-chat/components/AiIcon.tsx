import { AiProviderMonochromeIcon } from '../../../components/MinimalIcons';
import { cn } from '../../../lib/utils';
import { resolveAiProviderId } from '../utils/providerAssets';
import { type AiConfigView, providerInfo } from '../utils/providers';

type AiIconProps = AiConfigView & {
  size?: number;
  className?: string;
};

const AiIcon = ({ provider, modelId, size = 24, className = '' }: AiIconProps) => {
  const actualProvider = resolveAiProviderId(provider, modelId);
  const info = providerInfo(actualProvider);

  return (
    <span
      className={cn(
        'inline-flex items-center justify-center rounded-lg border border-gray-200 bg-gray-50 text-gray-800 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-100',
        className,
      )}
      style={{ width: size, height: size }}
      aria-label={info.name}
    >
      <AiProviderMonochromeIcon provider={actualProvider} size={Math.max(15, size * 0.62)} />
    </span>
  );
};

export default AiIcon;
