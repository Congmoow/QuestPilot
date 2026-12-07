import type { SVGAttributes } from 'react';
import { WrongBookEmptySvg } from '../../../components/MinimalIcons';

type CuotiIconProps = SVGAttributes<SVGElement> & {
  size?: number;
};

const CuotiIcon = ({
  size = 96,
  className = 'text-gray-500 dark:text-gray-400',
  ...props
}: CuotiIconProps) => (
  <WrongBookEmptySvg size={Math.min(size, 108)} className={className} {...props} />
);

export default CuotiIcon;
