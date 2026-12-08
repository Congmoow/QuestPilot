import type { SVGAttributes } from 'react';
import { WrongBookEmptySvg } from '../../../components/MinimalIcons';

type CuotiIconProps = SVGAttributes<SVGElement> & {
  size?: number;
};

const CuotiIcon = ({
  size = 34,
  className = 'text-gray-700 dark:text-gray-300',
  ...props
}: CuotiIconProps) => (
  <WrongBookEmptySvg size={Math.min(size, 48)} className={className} {...props} />
);

export default CuotiIcon;
