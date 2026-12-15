import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';

interface Props<T extends string> {
  id: string;
  value: T;
  options: ReadonlyArray<readonly [T, string]>;
  disabled?: boolean;
  onChange: (value: T) => void;
  'aria-label'?: string;
}

/**
 * A shadcn select over `[value, label]` pairs. The trigger carries `id`, so a
 * `<label htmlFor>` names it. Never pass `''`: Radix reserves it for "no choice".
 */
export default function SettingsSelect<T extends string>({
  id,
  value,
  options,
  disabled,
  onChange,
  'aria-label': ariaLabel,
}: Props<T>) {
  return (
    <Select value={value} disabled={disabled} onValueChange={(v) => onChange(v as T)}>
      <SelectTrigger id={id} aria-label={ariaLabel} size="sm" className="min-w-40">
        <SelectValue />
      </SelectTrigger>
      <SelectContent position="popper" align="end">
        {options.map(([v, label]) => (
          <SelectItem key={v} value={v}>
            {label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
