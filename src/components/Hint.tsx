import type { ReactElement } from 'react';
import { Kbd } from '@/components/ui/kbd';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';

export const HINT_DELAY_MS = 400;

interface HintProps {
  label: string;
  keys?: string[];
  side?: 'top' | 'bottom' | 'left' | 'right';
  children: ReactElement;
}

export default function Hint({ label, keys, side = 'bottom', children }: HintProps) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent side={side} className="flex items-center gap-2">
        <span>{label}</span>
        {keys?.map((k, i) => (
          <Kbd key={i} className="bg-white/15 text-white">
            {k}
          </Kbd>
        ))}
      </TooltipContent>
    </Tooltip>
  );
}
