import type { ItemSummary } from '../../types';
import { CodeIcon, JsonIcon } from '../icons';

/** Code and JSON: the first three non-blank-leading lines in monospace, unhighlighted. */
export default function CodeCard({ item }: { item: ItemSummary }) {
  const lines = item.preview.replace(/^\s*\n/, '').split(/\r?\n/).slice(0, 3);
  return (
    <>
      <div className="card-lead">
        <span className="tile">{item.kind === 'json' ? <JsonIcon /> : <CodeIcon />}</span>
      </div>
      <div className="card-body">
        <pre className="code-lines">
          {lines.map((line, i) => (
            <span key={i} className="code-line">
              {line || ' '}
            </span>
          ))}
        </pre>
      </div>
    </>
  );
}
