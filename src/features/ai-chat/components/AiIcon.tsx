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
        'inline-flex items-center justify-center text-gray-800 dark:text-gray-200',
        className,
      )}
      style={{ width: size, height: size }}
      aria-label={info.name}
    >
      <AiProviderMonochromeIcon provider={actualProvider} size={size} />
    </span>
  );
};

export default AiIcon;
